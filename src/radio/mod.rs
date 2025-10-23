#![allow(dead_code)]

pub mod sx1278;

use rtrs::object::Object;
use rtrs::time::Timeout;
use rtrs::logger;

extern crate alloc;
use alloc::boxed::Box;

logger!("radio");

#[derive(Debug)]
pub enum RadioError {
    BusError,
    BadVersion,
    Busy,
    InProgress,
    Timeout,
}

pub type RadioResult<T = ()> = Result<T, RadioError>;

pub enum RadioIoctl {
    Reset,
    Sleep,
    SetSpreadingFactor(u8),
    SetSyncWord(u32),
    SetPreambleSize(u32),
    SetLnaGain(u32),
}

pub trait RadioDriver {
    fn init(&mut self) -> RadioResult;

    fn abort(&mut self) -> RadioResult;
    fn busy(&mut self) -> bool;

    fn set_frequency(&mut self, freq: u32) -> RadioResult;
    fn set_baudrate(&mut self, baudrate: u32) -> RadioResult;
    fn set_bandwidth(&mut self, bandwidth: u32) -> RadioResult;

    fn get_power(&mut self) -> RadioResult<i8>;
    fn set_power(&mut self, power: i8) -> RadioResult;

    fn get_rssi(&mut self) -> RadioResult<i16>;

    fn irq_handler(&mut self);

    fn send(&mut self, data: &[u8]) -> RadioResult;
    fn recv(&mut self, timeout: Timeout) -> RadioResult<(&[u8], usize)>;

    fn ioctl(&mut self, cmd: RadioIoctl) -> RadioResult;
}

pub struct Radio {
    driver: Box<dyn RadioDriver + Send + Sync + 'static>,
}

impl Radio {
    pub fn new(driver: impl RadioDriver + Send + Sync + 'static) -> Self {
        Radio {
            driver: Box::new(driver),
        }
    }

    pub fn init(&mut self) -> RadioResult {
        (*self.driver).init()
    }

    pub fn abort(&mut self) -> RadioResult {
        (*self.driver).abort()
    }

    pub fn busy(&mut self) -> bool {
        (*self.driver).busy()
    }

    pub fn set_frequency(&mut self, freq: u32) -> RadioResult {
        (*self.driver).set_frequency(freq)
    }

    pub fn set_baudrate(&mut self, baudrate: u32) -> RadioResult {
        (*self.driver).set_baudrate(baudrate)
    }

    pub fn set_bandwidth(&mut self, bandwidth: u32) -> RadioResult {
        (*self.driver).set_bandwidth(bandwidth)
    }

    pub fn get_power(&mut self) -> RadioResult<i8> {
        (*self.driver).get_power()
    }

    pub fn set_power(&mut self, power: i8) -> RadioResult {
        (*self.driver).set_power(power)
    }

    pub fn get_rssi(&mut self) -> RadioResult<i16> {
        (*self.driver).get_rssi()
    }

    fn irq_handler(&mut self) {
        (*self.driver).irq_handler()
    }

    pub fn send(&mut self, data: &[u8]) -> RadioResult {
        (*self.driver).send(data)
    }

    pub fn recv(&mut self, timeout: Timeout) -> RadioResult<(&[u8], usize)> {
        (*self.driver).recv(timeout)
    }

    pub fn ioctl(&mut self, cmd: RadioIoctl) -> RadioResult {
        (*self.driver).ioctl(cmd)
    }
}

impl Object for Radio {}
