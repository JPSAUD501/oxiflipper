// SPDX-License-Identifier: GPL-3.0-only

//! A computer and a cable that are not there, for the roles to work with. The hardware's side does what the chip does: a
//! packet waits in the endpoint until the computer takes it, and nothing says that the cable is out.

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
use oxiflipper_usb::{CONTROL_PACKET, Control, End, Event, Gone, Kind, Wires};

type Packet = Vec<u8>;

/// The computer refused a request, which is what a stall says.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Refused;

#[derive(Default)]
struct Wire {
    events: VecDeque<Event>,
    /// What the computer sends along with a request, one packet at a time.
    data: Packet,
    control: Option<Next>,
    endpoints: BTreeMap<u8, Endpoint>,
    is_attached: bool,
    address: u8,
    was_woken: bool,
    waiting: Vec<Waker>,
}

/// What the device wants of the control channel.
enum Next {
    Says { packet: Packet, is_last: bool },
    Hears { is_last: bool },
    Accepts,
    Refuses,
}

struct Endpoint {
    is_enabled: bool,
    is_halted: bool,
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
        self.change(|wire| wire.events.push_back(Event::Reset));
    }

    /// Goes to sleep. A cable that is pulled out looks the same.
    pub fn sleep(&self) {
        self.change(|wire| wire.events.push_back(Event::Asleep));
    }

    pub fn wake(&self) {
        self.change(|wire| wire.events.push_back(Event::Awake));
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
            wire.control = None;
            wire.events.push_back(Event::Setup(setup));
        });
        let (mut answer, mut rest) = (Vec::new(), data);
        loop {
            match self.until(|wire| wire.control.take()).await {
                Next::Says { packet, is_last } => {
                    assert!(kind & 0x80 != 0 && packet.len() <= CONTROL_PACKET);
                    answer.extend(&packet);
                    let is_all = packet.len() < CONTROL_PACKET || answer.len() == usize::from(length);
                    // The computer does not know yet how long a packet is, and takes the first one for all.
                    assert!(is_last == is_all || is_last && self.0.borrow().address == 0);
                    self.change(|wire| wire.events.push_back(Event::Taken));
                    if is_last {
                        return Ok(answer);
                    }
                }
                Next::Hears { is_last } => {
                    let (packet, after) = rest.split_at(rest.len().min(CONTROL_PACKET));
                    assert!(kind & 0x80 == 0 && !packet.is_empty());
                    assert_eq!(is_last, after.is_empty());
                    rest = after;
                    self.change(|wire| {
                        wire.data = packet.to_vec();
                        wire.events.push_back(Event::Came);
                    });
                }
                Next::Accepts => {
                    assert!(rest.is_empty());
                    self.change(|wire| wire.events.push_back(Event::Taken));
                    return Ok(answer);
                }
                Next::Refuses => return Err(Refused),
            }
        }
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

    pub async fn write(&self, address: u8, packet: &[u8]) {
        self.until(|wire| {
            let endpoint = wire.endpoints.get_mut(&address)?;
            (endpoint.is_enabled && endpoint.packets.len() < endpoint.places)
                .then(|| endpoint.packets.push_back(packet.to_vec()))
        })
        .await;
    }
}

impl Cable {
    /// Looks at an endpoint until it gives something, or is turned off.
    fn poll<R>(
        &self,
        cx: &mut Context<'_>,
        end: End,
        look: impl FnOnce(&mut Endpoint) -> Option<R>,
    ) -> Poll<Result<R, Gone>> {
        let found = match self.0.borrow_mut().endpoints.get_mut(&end.0) {
            Some(endpoint) if endpoint.is_enabled => look(endpoint),
            _ => return Poll::Ready(Err(Gone)),
        };
        match found {
            Some(found) => Poll::Ready(Ok(self.change(|_| found))),
            None => {
                self.0.borrow_mut().waiting.push(cx.waker().clone());
                Poll::Pending
            }
        }
    }
}

/// The device's side.
impl Wires for Cable {
    fn attach(&self, is_attached: bool) {
        self.change(|wire| {
            (wire.events, wire.endpoints, wire.control) = Default::default();
            (wire.is_attached, wire.address) = (is_attached, 0);
        });
    }

    fn poll_event(&self, cx: &mut Context<'_>) -> Poll<Event> {
        let mut wire = self.0.borrow_mut();
        let Some(event) = wire.events.pop_front() else {
            wire.waiting.push(cx.waker().clone());
            return Poll::Pending;
        };
        drop(wire);
        if event == Event::Reset {
            self.turn_on(false);
            self.take_address(0);
        }
        Poll::Ready(event)
    }

    fn control(&self, next: Control<'_>) {
        let next = match next {
            Control::Send { packet, is_last } => Next::Says { packet: packet.to_vec(), is_last },
            Control::Receive { is_last } => Next::Hears { is_last },
            Control::Accept => Next::Accepts,
            Control::Refuse => Next::Refuses,
        };
        self.change(|wire| wire.control = Some(next));
    }

    fn received(&self, packet: &mut [u8; CONTROL_PACKET]) -> usize {
        let data = &self.0.borrow().data;
        packet[..data.len()].copy_from_slice(data);
        data.len()
    }

    fn take_address(&self, address: u8) {
        self.change(|wire| wire.address = address);
    }

    fn open(&self, end: End, _: Kind, _: u16, places: u8) {
        let places = places.into();
        let endpoint = Endpoint { is_enabled: false, is_halted: false, places, packets: VecDeque::new() };
        let before = self.0.borrow_mut().endpoints.insert(end.0, endpoint);
        assert!(before.is_none(), "two endpoints with one address");
    }

    fn turn_on(&self, is_on: bool) {
        self.change(|wire| {
            for endpoint in wire.endpoints.values_mut() {
                (endpoint.is_enabled, endpoint.is_halted, endpoint.packets) = (is_on, false, VecDeque::new());
            }
        });
    }

    fn halt(&self, end: End, is_halted: bool) {
        self.change(|wire| {
            if let Some(endpoint) = wire.endpoints.get_mut(&end.0) {
                (endpoint.is_halted, endpoint.packets) = (is_halted, VecDeque::new());
            }
        });
    }

    fn is_halted(&self, end: End) -> Option<bool> {
        let wire = self.0.borrow();
        wire.endpoints.get(&end.0).filter(|endpoint| endpoint.is_enabled).map(|endpoint| endpoint.is_halted)
    }

    fn poll_read(&self, cx: &mut Context<'_>, end: End, room: &mut [u8]) -> Poll<Result<usize, Gone>> {
        self.poll(cx, end, |endpoint| {
            let packet = endpoint.packets.pop_front()?;
            room.iter_mut().zip(&packet).for_each(|(place, byte)| *place = *byte);
            Some(packet.len())
        })
    }

    fn poll_write(&self, cx: &mut Context<'_>, end: End, packet: &[u8]) -> Poll<Result<(), Gone>> {
        self.poll(cx, end, |endpoint| {
            (endpoint.packets.len() < endpoint.places).then(|| endpoint.packets.push_back(packet.to_vec()))
        })
    }

    fn poll_taken(&self, cx: &mut Context<'_>, end: End) -> Poll<Result<(), Gone>> {
        self.poll(cx, end, |endpoint| endpoint.packets.is_empty().then_some(()))
    }

    fn wake(&self, is_signalling: bool) {
        self.change(|wire| wire.was_woken |= is_signalling);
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
