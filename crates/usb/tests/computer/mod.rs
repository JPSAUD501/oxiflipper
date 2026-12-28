// SPDX-License-Identifier: GPL-3.0-only

//! A computer and a cable that are not there, for the roles to work with. The hardware's side does what Embassy's driver
//! for the chip does: a packet waits in the endpoint until the computer takes it, and nothing says that the cable is out.

use std::{
    cell::RefCell,
    collections::{BTreeMap, VecDeque},
    future::poll_fn,
    pin::pin,
    rc::Rc,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    task::{Context, Poll, Wake, Waker},
};

use embassy_time::{Duration, MockDriver};
use embassy_usb::driver::{
    self, Direction, EndpointAddress, EndpointAllocError, EndpointConfig, EndpointDisabledError, EndpointError,
    EndpointInfo, Event, Speed, Unsupported,
};

type Packet = Vec<u8>;

/// The computer refused a request, which is what a stall says.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Refused;

#[derive(Default)]
struct Wire {
    events: VecDeque<Event>,
    /// What the computer sends along with a request.
    data: Packet,
    answer: Option<Result<Packet, Refused>>,
    endpoints: BTreeMap<u8, Endpoint>,
    is_attached: bool,
    was_woken: bool,
    waiting: Vec<Waker>,
}

struct Endpoint {
    is_enabled: bool,
    places: usize,
    packets: VecDeque<Packet>,
}

#[derive(Clone, Default)]
pub struct Cable(Rc<RefCell<Wire>>);

impl Cable {
    /// Every change wakes everybody, who looks again.
    fn change<R>(&self, change: impl FnOnce(&mut Wire) -> R) -> R {
        let mut wire = self.0.borrow_mut();
        let result = change(&mut wire);
        wire.waiting.drain(..).for_each(Waker::wake);
        result
    }

    async fn until<R>(&self, mut look: impl FnMut(&mut Wire) -> Option<R>) -> R {
        poll_fn(|context| {
            let mut wire = self.0.borrow_mut();
            if let Some(found) = look(&mut wire) {
                wire.waiting.drain(..).for_each(Waker::wake);
                return Poll::Ready(found);
            }
            wire.waiting.push(context.waker().clone());
            Poll::Pending
        })
        .await
    }
}

/// The computer's side.
impl Cable {
    pub async fn attached(&self, is_attached: bool) {
        self.until(|wire| (wire.is_attached == is_attached).then_some(())).await;
    }

    pub fn reset(&self) {
        self.change(|wire| wire.events.push_back(Event::Reset(Speed::Full)));
    }

    /// Goes to sleep. A cable that is pulled out looks the same.
    pub fn sleep(&self) {
        self.change(|wire| wire.events.push_back(Event::Suspend));
    }

    pub fn wake(&self) {
        self.change(|wire| wire.events.push_back(Event::Resume));
    }

    /// Ends when the device asked the computer to wake.
    pub async fn asked_to_wake(&self) {
        self.until(|wire| wire.was_woken.then_some(())).await;
    }

    pub async fn ask(&self, kind: u8, request: u8, value: u16, index: u16, length: u16) -> Result<Packet, Refused> {
        self.request(kind, request, value, index, length, &[]).await
    }

    pub async fn tell(&self, kind: u8, request: u8, value: u16, index: u16, data: &[u8]) -> Result<(), Refused> {
        self.request(kind, request, value, index, data.len() as u16, data).await.map(|_| ())
    }

    async fn request(
        &self,
        kind: u8,
        request: u8,
        value: u16,
        index: u16,
        length: u16,
        data: &[u8],
    ) -> Result<Packet, Refused> {
        let mut setup = [kind, request, 0, 0, 0, 0, 0, 0];
        for (pair, number) in setup[2..].chunks_mut(2).zip([value, index, length]) {
            pair.copy_from_slice(&number.to_le_bytes());
        }
        self.change(|wire| {
            wire.data = data.to_vec();
            wire.answer = None;
            wire.events.push_back(Event::Setup(setup));
        });
        self.until(|wire| wire.answer.take()).await
    }

    pub async fn descriptor(&self, kind: u8, number: u8, index: u16) -> Result<Packet, Refused> {
        let recipient = if kind >= 0x21 { 0x81 } else { 0x80 };
        self.ask(recipient, 6, u16::from_le_bytes([number, kind]), index, 255).await
    }

    pub async fn set_up(&self) {
        self.attached(true).await;
        self.reset();
        self.descriptor(1, 0, 0).await.unwrap();
        self.tell(0x00, 5, 9, 0, &[]).await.unwrap();
        self.tell(0x00, 9, 1, 0, &[]).await.unwrap();
    }

    /// All that says what the device is, under the names of the files in `upstream`.
    pub async fn describe(&self) -> BTreeMap<String, Packet> {
        let device = self.descriptor(1, 0, 0).await.unwrap();
        let configuration = self.descriptor(2, 0, 0).await.unwrap();
        let mut found = BTreeMap::from([("languages".to_owned(), self.descriptor(3, 0, 0).await.unwrap())]);
        for (name, index) in ["manufacturer", "product", "serial"].into_iter().zip(&device[14..17]) {
            if *index != 0 {
                found.insert(name.to_owned(), self.descriptor(3, *index, 0x0409).await.unwrap());
            }
        }
        let is_hid = configuration.windows(2).any(|pair| pair == [9, 0x21]);
        if is_hid {
            found.insert("report map".to_owned(), self.descriptor(0x22, 0, 0).await.unwrap());
        }
        found.extend([("device".to_owned(), device), ("configuration".to_owned(), configuration)]);
        found
    }

    /// Takes the next packet.
    pub async fn read(&self, address: u8) -> Packet {
        self.until(|wire| wire.endpoints.get_mut(&address)?.packets.pop_front()).await
    }

    /// Whether it took all that waits for it there.
    pub fn has_all(&self, address: u8) -> bool {
        self.0.borrow().endpoints[&address].packets.is_empty()
    }

    pub async fn write(&self, address: u8, packet: &[u8]) {
        self.until(|wire| {
            let endpoint = wire.endpoints.get_mut(&address)?;
            (endpoint.is_enabled && endpoint.packets.len() < endpoint.places)
                .then(|| endpoint.packets.push_back(packet.to_vec()))
        })
        .await;
    }
}

/// The device's side of an endpoint.
pub struct Side {
    info: EndpointInfo,
    cable: Cable,
}

impl Side {
    fn number(&self) -> u8 {
        self.info.addr.into()
    }

    /// Looks at the endpoint until it gives something, or is turned off.
    async fn until<R>(&self, mut look: impl FnMut(&mut Endpoint) -> Option<R>) -> Result<R, EndpointError> {
        self.cable
            .until(|wire| match wire.endpoints.get_mut(&self.number())? {
                Endpoint { is_enabled: false, .. } => Some(Err(EndpointError::Disabled)),
                endpoint => look(endpoint).map(Ok),
            })
            .await
    }
}

impl driver::Endpoint for Side {
    fn info(&self) -> EndpointInfo {
        self.info
    }

    async fn wait_enabled(&mut self) {
        self.cable.until(|wire| wire.endpoints[&self.number()].is_enabled.then_some(())).await;
    }

    fn is_enabled(&self) -> bool {
        self.cable.0.borrow().endpoints[&self.number()].is_enabled
    }

    async fn set_stalled(&mut self, _: bool) {}

    fn is_stalled(&self) -> bool {
        false
    }
}

impl driver::EndpointOut for Side {
    async fn read_transfer(&mut self, buffer: &mut [u8]) -> Result<usize, EndpointError> {
        let mut total = 0;
        loop {
            let packet = self.until(|endpoint| endpoint.packets.pop_front()).await?;
            buffer[total..total + packet.len()].copy_from_slice(&packet);
            total += packet.len();
            if packet.len() < usize::from(self.info.max_packet_size) || total == buffer.len() {
                return Ok(total);
            }
        }
    }
}

impl driver::EndpointIn for Side {
    async fn write_transfer(&mut self, data: &[u8], needs_zlp: bool) -> Result<(), EndpointError> {
        let size = usize::from(self.info.max_packet_size);
        let mut packets: Vec<_> = data.chunks(size).collect();
        if data.is_empty() || needs_zlp && data.len().is_multiple_of(size) {
            packets.push(&[]);
        }
        for packet in packets {
            self.until(|endpoint| {
                (endpoint.packets.len() < endpoint.places).then(|| endpoint.packets.push_back(packet.to_vec()))
            })
            .await?;
        }
        Ok(())
    }
}

pub struct Driver(pub Cable);

impl Driver {
    fn add(&mut self, config: &EndpointConfig, direction: Direction) -> Result<Side, EndpointAllocError> {
        // The chip gives the first number that has nothing in either direction to an endpoint with two packets.
        let endpoints = &mut self.0.0.borrow_mut().endpoints;
        let is_free = |index: usize| !endpoints.keys().any(|number| usize::from(number & 0xF) == index);
        let address = config
            .addr
            .or_else(|| (1..8).find(|index| is_free(*index)).map(|index| EndpointAddress::from_parts(index, direction)))
            .ok_or(EndpointAllocError)?;
        let endpoint =
            Endpoint { is_enabled: false, places: usize::from(config.buffers.max(1)), packets: VecDeque::new() };
        assert!(endpoints.insert(address.into(), endpoint).is_none(), "two endpoints with one address");
        let info = EndpointInfo::new(address, config.ep_type, config.max_packet_size, config.interval);
        Ok(Side { info, cable: self.0.clone() })
    }
}

impl driver::Driver<'_> for Driver {
    type EndpointOut = Side;
    type EndpointIn = Side;
    type Bus = Bus;

    fn max_speed(&self) -> Speed {
        Speed::Full
    }

    fn alloc_endpoint_out(&mut self, config: &EndpointConfig) -> Result<Side, EndpointAllocError> {
        self.add(config, Direction::Out)
    }

    fn alloc_endpoint_in(&mut self, config: &EndpointConfig) -> Result<Side, EndpointAllocError> {
        self.add(config, Direction::In)
    }

    fn start(self, _: u16) -> Bus {
        self.0.change(|wire| wire.events = [Event::PowerDetected].into());
        Bus(self.0)
    }
}

pub struct Bus(Cable);

/// The device is gone, and the next one has endpoints of its own.
impl Drop for Bus {
    fn drop(&mut self) {
        self.0.change(|wire| (wire.is_attached, wire.events, wire.endpoints) = Default::default());
    }
}

impl Bus {
    fn answer(&self, answer: Result<Packet, Refused>) {
        self.0.change(|wire| wire.answer = Some(answer));
    }
}

impl driver::Bus for Bus {
    async fn enable(&mut self) {
        self.0.change(|wire| wire.is_attached = true);
    }

    async fn disable(&mut self) {
        self.0.change(|wire| {
            wire.is_attached = false;
            wire.events = [Event::PowerDetected].into();
        });
    }

    async fn poll(&mut self) -> Event {
        self.0
            .until(|wire| {
                let event = wire.events.pop_front()?;
                if let Event::Reset(_) = event {
                    for endpoint in wire.endpoints.values_mut() {
                        (endpoint.is_enabled, endpoint.packets) = (false, VecDeque::new());
                    }
                }
                Some(event)
            })
            .await
    }

    fn control_max_packet_size(&self) -> usize {
        8
    }

    async fn control_data_out(&mut self, buffer: &mut [u8]) -> Result<usize, EndpointError> {
        let data = self.0.0.borrow().data.clone();
        buffer[..data.len()].copy_from_slice(&data);
        Ok(data.len())
    }

    async fn control_data_in(&mut self, data: &[u8], _: bool) -> Result<(), EndpointDisabledError> {
        self.answer(Ok(data.to_vec()));
        Ok(())
    }

    async fn control_accept(&mut self) {
        self.answer(Ok(Vec::new()));
    }

    async fn control_reject(&mut self) {
        self.answer(Err(Refused));
    }

    async fn control_accept_set_address(&mut self, _: u8) {
        self.answer(Ok(Vec::new()));
    }

    async fn endpoint_set_enabled(&mut self, address: EndpointAddress, is_enabled: bool) {
        self.0.change(|wire| {
            if let Some(endpoint) = wire.endpoints.get_mut(&address.into()) {
                endpoint.is_enabled = is_enabled;
            }
        });
    }

    fn endpoint_is_enabled(&mut self, address: EndpointAddress) -> bool {
        self.0.0.borrow().endpoints[&address.into()].is_enabled
    }

    async fn endpoint_set_stalled(&mut self, _: EndpointAddress, _: bool) {}

    fn endpoint_is_stalled(&mut self, _: EndpointAddress) -> bool {
        false
    }

    async fn remote_wakeup(&mut self) -> Result<(), Unsupported> {
        self.0.change(|wire| wire.was_woken = true);
        Ok(())
    }
}

struct Bell(AtomicBool);

impl Wake for Bell {
    fn wake(self: Arc<Self>) {
        self.0.store(true, Ordering::Relaxed);
    }
}

/// Runs it only when something wakes it, as the device does, and lets a millisecond pass whenever nothing does.
pub fn run<R>(work: impl Future<Output = R>) -> R {
    /// All tests have one clock.
    static CLOCK: Mutex<()> = Mutex::new(());
    let _clock = CLOCK.lock().unwrap_or_else(PoisonError::into_inner);

    let mut work = pin!(work);
    let bell = Arc::new(Bell(AtomicBool::new(true)));
    let waker = Waker::from(bell.clone());
    let mut silence = 0;
    loop {
        if bell.0.swap(false, Ordering::Relaxed) {
            silence = 0;
            if let Poll::Ready(result) = work.as_mut().poll(&mut Context::from_waker(&waker)) {
                return result;
            }
        } else {
            assert!(silence < 10_000, "nothing goes on any more");
            silence += 1;
            MockDriver::get().advance(Duration::from_millis(1));
        }
    }
}
