// SPDX-License-Identifier: GPL-3.0-only

//! The ways to a device. Whatever carries bytes both ways is a [`Stream`], and all the rest is the same for each.

use std::{
    fmt,
    io::{self, Read, Write},
    net::{Ipv4Addr, TcpStream},
    path::Path,
    str::FromStr,
    time::Duration,
};

use serialport::{SerialPortType, UsbPortInfo};

use crate::{Error, shell};

/// How often whoever reads looks whether it is over.
const GLANCE: Duration = Duration::from_millis(50);
/// How long one piece may take to go out.
const WRITE_WITHIN: Duration = Duration::from_secs(5);

/// The numbers of a Flipper on the cable. Other boards with the same chip have them too, so its name counts as well.
const FLIPPER: (u16, u16) = (0x0483, 0x5740);
/// It means nothing on this port, and has to be said.
const SPEED: u32 = 230_400;

/// Where a device is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Address {
    /// On a cable, by the name of its port.
    Usb(String),
    /// A simulated one, by its port on this computer.
    Simulator(u16),
    Bluetooth(String),
}

impl fmt::Display for Address {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Usb(port) => write!(to, "usb:{port}"),
            Self::Simulator(port) => write!(to, "sim:{port}"),
            Self::Bluetooth(name) => write!(to, "bluetooth:{name}"),
        }
    }
}

impl FromStr for Address {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self, Error> {
        match text.split_once(':') {
            Some(("usb", port)) if !port.is_empty() => Ok(Self::Usb(port.into())),
            Some(("bluetooth", name)) => Ok(Self::Bluetooth(name.into())),
            Some(("sim", port)) => port.parse().map(Self::Simulator).map_err(|_| Error::NoAddress(text.into())),
            _ => Err(Error::NoAddress(text.into())),
        }
    }
}

/// Bytes both ways. Reading gives up after a moment with nothing, with [`io::ErrorKind::TimedOut`] or
/// [`io::ErrorKind::WouldBlock`], so that nobody waits for ever.
pub struct Stream {
    pub read: Box<dyn Read + Send>,
    pub write: Box<dyn Write + Send>,
}

impl Address {
    /// Opens the way, up to where messages start.
    pub fn open(&self) -> Result<Stream, Error> {
        if let Self::Simulator(port) = self {
            return socket(*port).map_err(|why| self.not_there(why));
        }
        let mut stream = self.terminal()?;
        shell::start(&mut stream)
            .map_err(|error| if error.is_lost() { Error::CableOut(self.clone()) } else { error })?;
        Ok(stream)
    }

    /// Opens the way where the device has its line for commands, for a person or a script to type there.
    pub fn terminal(&self) -> Result<Stream, Error> {
        match self {
            Self::Usb(port) => serial(port).map_err(|error| match error.kind {
                serialport::ErrorKind::NoDevice if Path::new(port).exists() => Error::PortTaken(self.clone()),
                serialport::ErrorKind::Io(io::ErrorKind::PermissionDenied) if cfg!(windows) => {
                    Error::PortTaken(self.clone())
                }
                serialport::ErrorKind::Io(io::ErrorKind::PermissionDenied) => {
                    self.not_there("you may not open the port, and `oxi udev` prints the rule that lets you")
                }
                _ => self.not_there(error),
            }),
            Self::Simulator(_) => Err(self.not_there("a simulated Flipper has no line for commands")),
            Self::Bluetooth(_) => Err(Error::NoBluetooth),
        }
    }

    fn not_there(&self, why: impl fmt::Display) -> Error {
        Error::NotThere { address: self.clone(), why: why.to_string() }
    }
}

fn serial(port: &str) -> Result<Stream, serialport::Error> {
    // The device hears by this line that someone came, and that they left. Nobody else can open the port meanwhile.
    let read = serialport::new(port, SPEED).timeout(GLANCE).dtr_on_open(true).open()?;
    let mut write = read.try_clone()?;
    write.set_timeout(WRITE_WITHIN)?;
    Ok(Stream { read: Box::new(read), write: Box::new(write) })
}

fn socket(port: u16) -> io::Result<Stream> {
    let write = TcpStream::connect((Ipv4Addr::LOCALHOST, port))?;
    write.set_nodelay(true)?;
    write.set_read_timeout(Some(GLANCE))?;
    write.set_write_timeout(Some(WRITE_WITHIN))?;
    Ok(Stream { read: Box::new(write.try_clone()?), write: Box::new(write) })
}

/// A device that is there. Nobody opened it, so nobody knows yet which firmware it has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub address: Address,
    /// What the cable calls it, such as "Flipper Amor3a".
    pub name: String,
}

/// The devices on the cables of this computer. It opens none of them.
pub fn find() -> Vec<Found> {
    // A computer without this folder has no ports, and to ask for them there would panic.
    if cfg!(target_os = "linux") && !Path::new("/sys/class/tty").exists() {
        return Vec::new();
    }
    let ports = serialport::available_ports().unwrap_or_default().into_iter();
    // A Mac has each port twice, and those with this name wait for a modem to call.
    let ports = ports.filter(|port| !port.port_name.starts_with("/dev/tty."));
    let found = ports.filter_map(|port| match port.port_type {
        SerialPortType::UsbPort(usb) => Some(Found { address: Address::Usb(port.port_name), name: name_of(&usb)? }),
        _ => None,
    });
    found.collect()
}

fn name_of(usb: &UsbPortInfo) -> Option<String> {
    let serial = usb.serial_number.as_deref().unwrap_or_default();
    let own = serial.strip_prefix("flip_");
    let is_theirs = own.is_some() || usb.manufacturer.as_deref().is_some_and(|made| made.contains("Flipper"));
    let is_flipper = (usb.vid, usb.pid) == FLIPPER && is_theirs;
    is_flipper.then(|| format!("Flipper {}", own.unwrap_or(serial)).trim_end().to_owned())
}

/// The device that someone named, or the only one that is there. A simulated one has to be named.
pub fn address(named: Option<&str>) -> Result<Address, Error> {
    if let Some(named) = named {
        return named.parse();
    }
    only(find())
}

fn only(mut found: Vec<Found>) -> Result<Address, Error> {
    match found.len() {
        0 => Err(Error::NoDevice),
        1 => Ok(found.remove(0).address),
        _ => Err(Error::Several(found)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn another_board_with_the_same_chip_is_not_a_flipper() {
        let usb = |serial: &str, manufacturer: &str| UsbPortInfo {
            vid: 0x0483,
            pid: 0x5740,
            serial_number: Some(serial.into()),
            manufacturer: Some(manufacturer.into()),
            product: None,
        };
        assert_eq!(name_of(&usb("flip_Amor3a", "Flipper Devices Inc.")).as_deref(), Some("Flipper Amor3a"));
        // Windows says who wrote the driver, and not who made the device.
        assert_eq!(name_of(&usb("flip_Amor3a", "Microsoft")).as_deref(), Some("Flipper Amor3a"));
        assert_eq!(name_of(&usb("3957346F3335", "STMicroelectronics")), None);
    }

    #[test]
    fn without_a_name_there_has_to_be_just_one() {
        let one = Found { address: Address::Usb("one".into()), name: "Flipper One".into() };
        assert!(matches!(only(Vec::new()), Err(Error::NoDevice)));
        assert_eq!(only(vec![one.clone()]).ok(), Some(one.address.clone()));
        assert!(matches!(only(vec![one.clone(), one]), Err(Error::Several(found)) if found.len() == 2));
    }
}
