mod registers;
mod types;


extern crate alloc;
use alloc::boxed::Box;

use rtrs::bus::Bus;
use rtrs::time::Timeout;
use rtrs::{cap, ignore, trace, info, warn, error};

use crate::radio::{Radio, RadioIoctl, RadioResult, RadioError, LOGGER, RadioDriver};

use registers::*;
use types::*;
use crate::sx1278_lora_map_dio;

macro_rules! check_bus_op {
    ($expr:expr) => {
        match $expr {
            Ok(val) => val,
            Err(_) => return RadioResult::Err(RadioError::BusError),
        }
    };
}

#[derive(PartialEq, Eq, Copy, Clone)]
enum SX1278RadioDriverState {
    Idle,
    Tx,
    WaitingTxDone,
    Rx,
}

pub struct SX1278RadioDriver<BusError: Default + 'static = ()> {
    bus:             Box<dyn Bus<Error = BusError> + Send + Sync + 'static>,

    state:           SX1278RadioDriverState,
    timeout:         Timeout,

    rx_payload:      [u8; SX1278_MAX_PAYLOAD_SIZE],
    rx_payload_size: usize,

    irq_flags:       u8,
    last_rssi:       i16,

    irq_enabled:     bool,

    // TODO: Reset Pin
}

impl<BusError: Default + 'static> SX1278RadioDriver<BusError> {
    pub fn new(bus: impl Bus<Error = BusError> + Send + Sync + 'static) -> Self {
        Self {
            bus:             Box::new(bus),
            state:           SX1278RadioDriverState::Idle,
            timeout:         Timeout::new(0),
            rx_payload:      [0; SX1278_MAX_PAYLOAD_SIZE],
            rx_payload_size: 0,
            irq_flags:       0,
            last_rssi:       0,
            irq_enabled:     false,
        }
    }

    pub fn create_radio(bus: impl Bus<Error = BusError> + Send + Sync + 'static) -> Radio {
        Radio::new(Self::new(bus))
    }

    pub fn set_irq_enabled(&mut self, enabled: bool) {
        self.irq_enabled = enabled;
    }

    fn write_reg(&mut self, reg: u8, value: u8) -> RadioResult {
        let tx_data = [reg | 0x80, value];
        let mut rx_data = [0, 0];

        check_bus_op!((*self.bus).lock());
        check_bus_op!((*self.bus).transfer(&tx_data, &mut rx_data));
        check_bus_op!((*self.bus).unlock());

        trace!(level: 3, "write_reg: reg=0x{:x} val=0x{:x} data=({:x} {:x})",
            reg, value, tx_data[0], tx_data[1]);

        Ok(())
    }

    fn read_reg(&mut self, reg: u8) -> RadioResult<u8> {
        let tx_data = [reg & 0x7F, 0];
        let mut rx_data = [0, 0];

        check_bus_op!((*self.bus).lock());
        check_bus_op!((*self.bus).transfer(&tx_data, &mut rx_data));
        check_bus_op!((*self.bus).unlock());

        trace!(level: 3, "read_reg: reg=0x{:x} res=({:x} {:x})",
            reg, rx_data[0], rx_data[1]);

        Ok(rx_data[1])
    }

    fn write_burst(&mut self, mut reg: u8, data: &[u8]) -> RadioResult {
        check_bus_op!((*self.bus).lock());

        reg |= 0x80;
        check_bus_op!((*self.bus).send(reg));


        for byte in data {
            check_bus_op!((*self.bus).send(*byte));
            check_bus_op!((*self.bus).recv());
        }

        check_bus_op!((*self.bus).unlock());

        trace!(level: 3, "write_burst: reg=0x{:x} size={}", reg, data.len());

        Ok(())
    }

    fn goto_op_mode(&mut self, op_mode: SX1278OpMode) -> RadioResult {
        trace!(level: 2, "Goto OpMode: {:?}", op_mode);
        self.write_reg(SX1278_REG_OP_MODE, SX1278_OP_MODE_LORA_PREFIX | Into::<u8>::into(op_mode))
    }

    fn set_ocp(&mut self, mut current: u8) -> RadioResult {
        current = cap!(current, 45, 240);

        trace!(level: 2, "Set OCP: {:?}", current);

        if current <= 120 {
            current = (current - 45) / 5;
        } else if current <= 240 {
            current = (current - 30) / 10;
        }

        self.write_reg(SX1278_REG_OCP, current + (1 << 5))
    }

    fn enable_crc(&mut self, enabled: bool) -> RadioResult {
        trace!(level: 2, "Enable CRC: {}", enabled as u8);

        let cfg = self.read_reg(SX1278_LORA_REG_MODEM_CFG_2)?;
        self.write_reg(SX1278_LORA_REG_MODEM_CFG_2, cfg | ((enabled as u8) << 2))
    }

    fn enable_implicit_header_mode(&mut self, enabled: bool) -> RadioResult {
        trace!(level: 2, "Enable Implicit HDR: {}", enabled as u8);

        let cfg = self.read_reg(SX1278_LORA_REG_MODEM_CFG_1)?;
        self.write_reg(SX1278_LORA_REG_MODEM_CFG_1, if enabled { cfg | 1 } else { cfg & !1 })
    }

    fn set_crc_rate(&mut self, crc_rate: SX1278CrcRate) -> RadioResult {
        trace!(level: 2, "Set CRC Rate: {:?}", crc_rate);

        let cfg = self.read_reg(SX1278_LORA_REG_MODEM_CFG_1)?;
        self.write_reg(SX1278_LORA_REG_MODEM_CFG_1, (Into::<u8>::into(crc_rate) << 1) | cfg)
    }

    fn set_rx_symbol_timeout(&mut self, timeout: u16) -> RadioResult {
        trace!(level: 2, "Set RX Syn Timeout: {}", timeout);

        let cfg = self.read_reg(SX1278_LORA_REG_MODEM_CFG_2)?;
        self.write_reg(SX1278_LORA_REG_MODEM_CFG_2, cfg | (((timeout >> 8) as u8) & 0x3))?;
        self.write_reg(SX1278_LORA_REG_SYMB_TIMEOUT_LSB, (timeout & 0xFF) as u8)
    }

    fn set_spreading_factor(&mut self, mut factor: u8) -> RadioResult {
        factor = cap!(factor, 6, 12);

        trace!(level: 2, "Set SF: {}", factor);

        let cfg = self.read_reg(SX1278_LORA_REG_MODEM_CFG_2)?;
        self.write_reg(SX1278_LORA_REG_MODEM_CFG_2, cfg | (factor << 4))
    }

    fn check_tx_done(&mut self) -> RadioResult {
        if !self.irq_enabled {
            self.irq_handler();
        }

        if self.irq_flags & SX1278_LORA_IRQ_FLAGS_TX_DONE != 0 || self.timeout.expired() {
            trace!(level: 2, "TX Done");

            self.state = SX1278RadioDriverState::Idle;
            self.goto_op_mode(SX1278OpMode::Sleep)?;
            Ok(())
        } else {
            Err(RadioError::InProgress)
        }
    }
}

impl<BusError: Default + 'static> super::RadioDriver for SX1278RadioDriver<BusError> {
    fn init(&mut self) -> RadioResult {
        self.irq_flags       = 0;
        self.last_rssi       = -127;
        self.rx_payload_size = 0;

        info!("Initializing SX1278 radio...");

        let version = self.read_reg(SX1278_REG_VERSION)?;

        trace!(level: 1, "HW Version: {:x}", version);

        if version != SX1278_HW_VERSION {
            return Err(RadioError::BadVersion);
        }

        self.write_reg(SX1278_REG_OP_MODE, SX1278OpMode::Sleep.into())?;

        self.goto_op_mode(SX1278OpMode::Sleep)?;

        self.write_reg(SX1278_LORA_REG_MODEM_CFG_1, 0)?;
        self.write_reg(SX1278_LORA_REG_MODEM_CFG_2, 0)?;
        self.set_frequency(433000)?;
        self.set_power(17)?;
        self.set_ocp(120)?;
        self.write_reg(SX1278_REG_LNA, 0x23)?;
        self.enable_crc(false)?;
        self.enable_implicit_header_mode(false)?;
        self.set_rx_symbol_timeout(0x2FF)?;
        self.set_spreading_factor(8)?;
        self.set_crc_rate(SX1278CrcRate::_4_7)?;
        self.set_bandwidth(125000)?;
        self.ioctl(RadioIoctl::SetPreambleSize(10))?;

        self.goto_op_mode(SX1278OpMode::Standby)?;

        info!(level: 1, "Initialization OK");

        Ok(())
    }

    fn abort(&mut self) -> RadioResult {
        trace!(level: 1, "Abort");

        // TODO: Check if need to go to standby
        self.goto_op_mode(SX1278OpMode::Standby)?;
        self.goto_op_mode(SX1278OpMode::Sleep)?;
        self.state = SX1278RadioDriverState::Idle;

        Ok(())
    }

    fn busy(&mut self) -> bool {
        self.state != SX1278RadioDriverState::Idle
    }

    fn set_frequency(&mut self, freq: u32) -> RadioResult {
        info!(level: 1, "Set frequency: {}", freq);

        let freq = ((freq/1000) * 524288) >> 5;

        self.write_reg(SX1278_REG_FRF_MSB, ((freq >> 16) & 0xFF) as u8)?;
        self.write_reg(SX1278_REG_FRF_MID, ((freq >> 8)  & 0xFF) as u8)?;
        self.write_reg(SX1278_REG_FRF_LSB, ( freq        & 0xFF) as u8)
    }

    fn set_baudrate(&mut self, _baudrate: u32) -> RadioResult {
        warn!("set_baudrate isn't implemented for SX1278");

        Ok(())
    }

    fn set_bandwidth(&mut self, bandwidth: u32) -> RadioResult {
        info!(level: 1, "Set bandwidth: {}", bandwidth);

        let bandwidth = SX1278BandwidthKHz::map(bandwidth);
        let bandwidth: u8 = bandwidth.into();
        let cfg = self.read_reg(SX1278_LORA_REG_MODEM_CFG_1)?;

        self.write_reg(SX1278_LORA_REG_MODEM_CFG_1, (bandwidth << 4) | cfg)
    }

    fn get_power(&mut self) -> RadioResult<i8> {
        let power = self.read_reg(SX1278_REG_PA_CFG)?;
        let power = <SX1278PowerDb as From<u8>>::from(power);

        Ok(power.map_rev())
    }

    fn set_power(&mut self, power: i8) -> RadioResult {
        let power = cap!(power, 1, SX1278_LORA_MAX_PA as i8);
        let power = SX1278PowerDb::map(power);

        info!(level: 1, "Set power: {:?}db", power);

        self.write_reg(SX1278_REG_PA_CFG, power.into())
    }

    fn get_rssi(&mut self) -> RadioResult<i16> {
        // FIXME: Should use HF_SUB or LF_SUB?
        Ok(SX1278_LORA_RSSI_HF_SUB + self.last_rssi)
    }

    fn irq_handler(&mut self) {
        if let Ok(irq_flags) = self.read_reg(SX1278_LORA_REG_IRQ_FLAGS) {
            if irq_flags != 0 {
                ignore!(self.write_reg(SX1278_LORA_REG_IRQ_FLAGS, irq_flags));
            }
            self.irq_flags = irq_flags;
        }
    }

    fn send(&mut self, data: &[u8]) -> RadioResult {
        match self.state {
            SX1278RadioDriverState::Idle => {
                trace!(level: 2, "TX");

                self.state = SX1278RadioDriverState::Tx;

                if !self.irq_enabled {
                    self.irq_handler();
                }

                self.irq_flags = 0;

                self.goto_op_mode(SX1278OpMode::Standby)?;

                self.write_reg(SX1278_REG_DIO_MAP_1, sx1278_lora_map_dio!(DIO0, SX1278_LORA_DIO_0_TX_DONE))?;

                let fifo_ptr = self.read_reg(SX1278_LORA_REG_FIFO_TX_BASE_ADDR)?;

                self.write_reg(SX1278_LORA_REG_FIFO_ADDR_PTR, fifo_ptr)?;
                self.write_reg(SX1278_LORA_REG_PAYLOAD_LEN, data.len() as u8)?;
                self.write_burst(SX1278_REG_FIFO, data)?;

                self.goto_op_mode(SX1278OpMode::Tx)?;

                self.state = SX1278RadioDriverState::WaitingTxDone;

                self.timeout = Timeout::new(100);

                rtrs::time::delay_ms(20);

                Err(RadioError::InProgress)
            }
            SX1278RadioDriverState::Tx => {
                self.state = SX1278RadioDriverState::WaitingTxDone;
                Err(RadioError::InProgress)
            }
            SX1278RadioDriverState::WaitingTxDone => {
                self.check_tx_done()
            }
            SX1278RadioDriverState::Rx => {
                Err(RadioError::Busy)
            }
        }
    }

    fn recv(&mut self, timeout: Timeout) -> RadioResult<(&[u8], usize)> {
        match self.state {
            SX1278RadioDriverState::Idle => {
                trace!(level: 2, "RX");

                if !self.irq_enabled {
                    self.irq_handler();
                }

                self.irq_flags = 0;

                self.timeout = timeout;

                self.goto_op_mode(SX1278OpMode::Standby)?;
                self.write_reg(SX1278_REG_DIO_MAP_1, sx1278_lora_map_dio!(DIO0, SX1278_LORA_DIO_0_RX_DONE))?;
                self.goto_op_mode(SX1278OpMode::RxSingle)?;

                self.state = SX1278RadioDriverState::Rx;

                Err(RadioError::InProgress)
            }
            SX1278RadioDriverState::Rx => {
                if timeout.expired() {
                    trace!(level: 2, "RX Timeout");
                    self.goto_op_mode(SX1278OpMode::Sleep)?;
                    return Err(RadioError::Timeout);
                }

                if !self.irq_enabled {
                    self.irq_handler();
                }

                if self.irq_flags & SX1278_LORA_IRQ_FLAGS_VALID_HDR != 0 {
                    self.last_rssi = self.read_reg(SX1278_LORA_REG_LAST_PKT_RSSI_VAL)? as i16;
                }

                if self.irq_flags & SX1278_LORA_IRQ_FLAGS_RX_DONE != 0 {
                    trace!(level: 2, "RX Done");

                    self.state = SX1278RadioDriverState::Idle;

                    self.goto_op_mode(SX1278OpMode::Standby)?;

                    self.rx_payload_size = cap!(self.read_reg(SX1278_LORA_REG_RX_NB_BYTES)? as usize, 0, SX1278_MAX_PAYLOAD_SIZE);

                    let fifo_ptr = self.read_reg(SX1278_LORA_REG_FIFO_RX_CURRENT_ADDR)?;
                    self.write_reg(SX1278_LORA_REG_FIFO_ADDR_PTR, fifo_ptr)?;

                    for i in 0..self.rx_payload_size {
                        self.rx_payload[i] = self.read_reg(SX1278_REG_FIFO)?;
                    }

                    self.goto_op_mode(SX1278OpMode::Sleep)?;

                    Ok((&self.rx_payload, self.rx_payload_size))
                } else {
                    Err(RadioError::InProgress)
                }
            }
            SX1278RadioDriverState::WaitingTxDone => {
                self.check_tx_done()?;
                Err(RadioError::Busy)
            }
            _ => {
                Err(RadioError::Busy)
            }
        }
    }

    fn ioctl(&mut self, cmd: RadioIoctl) -> RadioResult {
        match cmd {
            RadioIoctl::Reset => {
                info!(level: 1, "Reset");
                // TODO:
            }

            RadioIoctl::Sleep => {
                info!(level: 1, "Sleep");
                self.goto_op_mode(SX1278OpMode::Sleep)?;
            }

            RadioIoctl::SetSyncWord(sync_word) => {
                info!(level: 1, "Set SyncWord {}", sync_word);
                self.write_reg(SX1278_LORA_REG_SYNC_WORD, (sync_word & 0xFF) as u8)?;
            }

            RadioIoctl::SetPreambleSize(preamble_size) => {
                info!(level: 1, "Set Preamble {}", preamble_size);
                self.write_reg(SX1278_LORA_REG_PREAMBLE_MSB, ((preamble_size >> 8) & 0xFF) as u8)?;
                self.write_reg(SX1278_LORA_REG_PREAMBLE_LSB, ((preamble_size     ) & 0xFF) as u8)?;
            }

            RadioIoctl::SetLnaGain(lna_gain) => {
                info!(level: 1, "Set LNA {}", lna_gain);
                // TODO:
            }

            RadioIoctl::SetSpreadingFactor(spreading_factor) => {
                info!(level: 1, "Set SF {}", spreading_factor);
                self.set_spreading_factor(spreading_factor)?;
            }
        }

        Ok(())
    }
}
