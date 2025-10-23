#![allow(dead_code)]

use core::fmt::{Debug, Result, Formatter};
use rtrs::map_range;

pub(crate) const SX1278_HW_VERSION: u8          = 0x12;
pub(crate) const SX1278_OP_MODE_LORA_PREFIX: u8 = 0x80;

pub(crate) const SX1278_LORA_MAX_PA: u8         = 20;
pub(crate) const SX1278_MAX_PAYLOAD_SIZE: usize = 64;

pub(crate) const SX1278_LORA_RSSI_HF_SUB: i16   = -157;
pub(crate) const SX1278_LORA_RSSI_LF_SUB: i16   = -164;

#[derive(Debug, Copy, Clone)]
pub(crate) enum SX1278OpMode {
    Sleep        = 0,
    Standby      = 1,
    FsTx         = 2,
    Tx           = 3,
    FsRx         = 4,
    RxContinuous = 5,
    RxSingle     = 6,
    Cad          = 7,
}

impl Into<u8> for SX1278OpMode {
    fn into(self) -> u8 {
        self as u8
    }
}

#[derive(Copy, Clone)]
pub(crate) enum SX1278CrcRate {
    _4_5 = 1,
    _4_6 = 2,
    _4_7 = 3,
    _4_8 = 4,
}

impl Into<u8> for SX1278CrcRate {
    fn into(self) -> u8 {
        self as u8
    }
}

impl Debug for SX1278CrcRate {
    fn fmt(&self, f: &mut Formatter<'_>) -> Result {
        match self {
            Self::_4_5 => write!(f, "4.5"),
            Self::_4_6 => write!(f, "4.6"),
            Self::_4_7 => write!(f, "4.7"),
            Self::_4_8 => write!(f, "4.8"),
        }
    }
}

#[derive(Copy, Clone)]
pub(crate) enum SX1278PowerDb {
    _11 = 0xF6,
    _14 = 0xF9,
    _17 = 0xFC,
    _20 = 0xFF,
}

impl SX1278PowerDb {
    pub fn map(power: i8) -> Self {
        map_range!(
            power,
            Self::_20,
            (-128, 0,   Self::_11),
            (0,    10,  Self::_11),
            (11,   13,  Self::_11),
            (14,   16,  Self::_14),
            (17,   19,  Self::_17),
            (20,   127, Self::_20)
        )
    }

    pub fn map_rev(self) -> i8 {
        match self {
            Self::_11 => 11,
            Self::_14 => 14,
            Self::_17 => 17,
            Self::_20 => 20,
        }
    }
}

impl From<u8> for SX1278PowerDb {
    fn from(power: u8) -> Self {
        match power {
            _ if power == Self::_11.into() => Self::_11,
            _ if power == Self::_14.into() => Self::_14,
            _ if power == Self::_17.into() => Self::_17,
            _ if power == Self::_20.into() => Self::_20,
            _                              => Self::_11
        }
    }
}

impl Into<u8> for SX1278PowerDb {
    fn into(self) -> u8 {
        self as u8
    }
}

impl Debug for SX1278PowerDb {
    fn fmt(&self, f: &mut Formatter<'_>) -> Result {
        match self {
            Self::_11 => write!(f, "11"),
            Self::_14 => write!(f, "14"),
            Self::_17 => write!(f, "17"),
            Self::_20 => write!(f, "20"),
        }
    }
}

#[derive(Copy, Clone)]
pub(crate) enum SX1278BandwidthKHz {
    _7_8  = 0,
    _10_4 = 1,
    _15_6 = 2,
    _20_8 = 3,
    _31_2 = 4,
    _41_7 = 5,
    _62_5 = 6,
    _125  = 7,
    _250  = 8,
    _500  = 9,
}

impl SX1278BandwidthKHz {
    pub fn map(bandwidth: u32) -> Self {
        map_range!(
            bandwidth,
            Self::_500,
            (1,      7799,   Self::_7_8),
            (7800,   10399,  Self::_7_8),
            (10400,  15599,  Self::_10_4),
            (15600,  20799,  Self::_15_6),
            (20800,  31199,  Self::_20_8),
            (31200,  41699,  Self::_31_2),
            (41700,  62499,  Self::_41_7),
            (62500,  124999, Self::_62_5),
            (125000, 249000, Self::_125),
            (250000, 499000, Self::_250),
            (500000, 999999, Self::_500)
        )
    }
}

impl Into<u8> for SX1278BandwidthKHz {
    fn into(self) -> u8 {
        self as u8
    }
}

impl Debug for SX1278BandwidthKHz {
    fn fmt(&self, f: &mut Formatter<'_>) -> Result {
        match self {
            Self::_7_8  => write!(f, "7800"),
            Self::_10_4 => write!(f, "10400"),
            Self::_15_6 => write!(f, "15600"),
            Self::_20_8 => write!(f, "20800"),
            Self::_31_2 => write!(f, "31200"),
            Self::_41_7 => write!(f, "41700"),
            Self::_62_5 => write!(f, "62500"),
            Self::_125  => write!(f, "125000"),
            Self::_250  => write!(f, "25000"),
            Self::_500  => write!(f, "50000"),
        }
    }
}
