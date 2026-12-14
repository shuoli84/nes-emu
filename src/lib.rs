//! NES and Famicom emulator core for Rust and WebAssembly.
//! Adapted from [ChaoswareHQ/x-nes](https://github.com/ChaoswareHQ/x-nes). See LICENSE.
#![allow(
    clippy::all,
    clippy::pedantic,
    clippy::nursery,
    dead_code,
    unused_imports
)]

extern crate alloc;

pub mod apu;
pub mod bus;
pub mod controller;
pub mod cpu;
pub mod mapper;
pub mod ops;
pub mod ppu;
pub mod rom;
pub mod util;

use bus::Bus;
use cpu::{CpuRp2a03, FLAG_BREAK, FLAG_INTERRUPT};
use mapper::Mapper;
use ops::{BASE_CYCLES, TABLE};
use rom::Rom;

pub const SCREEN_W: u32 = 256;
pub const SCREEN_H: u32 = 240;
pub const CROP_TOP_LINES: u32 = 8;
pub const CROP_BOTTOM_LINES: u32 = 8;
pub const CROPPED_SCREEN_H: u32 = SCREEN_H - CROP_TOP_LINES - CROP_BOTTOM_LINES;
pub const SAMPLE_RATE: u32 = 44_100;

/// Guardrail cycle ceiling per frame (~2x a normal 29,780-cycle NTSC frame).
const MAX_CYCLES_PER_FRAME: u64 = 60_000;

/// Standard NES / Famicom controller button bitmasks (active-high).
pub mod btn {
    pub const A: u8 = 1 << 0;
    pub const B: u8 = 1 << 1;
    pub const SELECT: u8 = 1 << 2;
    pub const START: u8 = 1 << 3;
    pub const UP: u8 = 1 << 4;
    pub const DOWN: u8 = 1 << 5;
    pub const LEFT: u8 = 1 << 6;
    pub const RIGHT: u8 = 1 << 7;
}

/// 0: Classic balanced NTSC 2C02 palette (RGB24 packed as 0x00RRGGBB).
static PALETTE_NTSC: [u32; 64] = [
    0x545454, 0x001E74, 0x080090, 0x440088, 0x7C005C, 0xA4001C, 0xA80000, 0x880000, 0x5C2800,
    0x284400, 0x005400, 0x005030, 0x004444, 0x000000, 0x000000, 0x000000, 0xB4B4B4, 0x0C54C4,
    0x303CD8, 0x742CC4, 0xAC1898, 0xD8004C, 0xDC0800, 0xBC3000, 0x805000, 0x486800, 0x107800,
    0x007444, 0x00686C, 0x000000, 0x000000, 0x000000, 0xFCFCFC, 0x64B0FC, 0x9090FC, 0xC87CFC,
    0xFC74FC, 0xFC74B8, 0xFC7870, 0xFC9838, 0xF0B800, 0xBCD000, 0x84DC48, 0x58D878, 0x44D0A8,
    0x000000, 0x000000, 0x000000, 0xFCFCFC, 0xC0E4FC, 0xD0D4FC, 0xE8CCFC, 0xFCC8FC, 0xFCC4E0,
    0xFCC8B8, 0xFCD4A0, 0xFCE090, 0xE4EC88, 0xC8F090, 0xA8F0A8, 0xB0ECC8, 0x000000, 0x000000,
    0x000000,
];

/// 1: Warm nostalgic CRT palette (softer highlights, warmer reds/oranges).
static PALETTE_WARM: [u32; 64] = [
    0x62625C, 0x002A70, 0x16148A, 0x4E0C80, 0x7A0854, 0x9C1222, 0x9E2008, 0x7E3400, 0x564200,
    0x2A5200, 0x0A5A08, 0x065432, 0x004650, 0x060606, 0x060606, 0x060606, 0xB6B4AC, 0x1A68C4,
    0x424CD8, 0x8038C2, 0xB22C94, 0xD42652, 0xD63818, 0xB85408, 0x886A00, 0x527C00, 0x228412,
    0x147E4A, 0x0E6E78, 0x080808, 0x080808, 0x080808, 0xFAF8F0, 0x6EB8FA, 0x9A9CF8, 0xCA88F8,
    0xF680F2, 0xFA80B8, 0xFA8674, 0xF8A446, 0xE8C01A, 0xBAD41E, 0x88DC54, 0x62D884, 0x52D0B4,
    0x4C4A46, 0x080808, 0x080808, 0xFAF8F0, 0xC6E6FA, 0xD6D8FA, 0xEAD0FA, 0xFACCFA, 0xFAC8E2,
    0xFACCB8, 0xFCD8A4, 0xF8E294, 0xE2EC90, 0xCCEFA0, 0xB4F0B4, 0xB4ECD0, 0xB8B6AE, 0x080808,
    0x080808,
];

/// 2: Sony CXA2025AS vibrant Famicom TV palette.
static PALETTE_VIVID: [u32; 64] = [
    0x585858, 0x00238C, 0x00139B, 0x2D0585, 0x5D0052, 0x7A0017, 0x7A0800, 0x5F1800, 0x352A00,
    0x093900, 0x003F00, 0x003C22, 0x00325D, 0x000000, 0x000000, 0x000000, 0xA1A1A1, 0x0053EE,
    0x153CFE, 0x6028E4, 0xA91D98, 0xD41E41, 0xD22C00, 0xAA4400, 0x6C5E00, 0x2D7300, 0x007D06,
    0x007852, 0x0069A9, 0x000000, 0x000000, 0x000000, 0xFFFFFF, 0x1FA5FE, 0x5E89FE, 0xB572FE,
    0xFE65F6, 0xFE6790, 0xFE773C, 0xFE9308, 0xC4B200, 0x79CA10, 0x3AD54A, 0x11D1A4, 0x06BFFE,
    0x424242, 0x000000, 0x000000, 0xFFFFFF, 0xA0D9FE, 0xBDCCFE, 0xE1C2FE, 0xFEBCFB, 0xFEBDD0,
    0xFEC5A9, 0xFED18E, 0xE9DE86, 0xC7E992, 0xA8EEB0, 0x95ECD9, 0x91E4FE, 0xACACAC, 0x000000,
    0x000000,
];

fn select_palette(palette_idx: usize) -> &'static [u32; 64] {
    match palette_idx {
        1 => &PALETTE_WARM,
        2 => &PALETTE_VIVID,
        _ => &PALETTE_NTSC,
    }
}

#[must_use]
pub fn tick(cpu: &mut CpuRp2a03, bus: &mut Bus) -> u8 {
    bus.dmc_tick();

    let start_cycle = bus.cpu_cycle;
    let mut cycles_extra = 0u8;

    let opcode = bus.read(cpu.pc());
    cpu.set_pc(cpu.pc().wrapping_add(1));
    let base_cycles = BASE_CYCLES[opcode as usize] as u64;
    bus.penultimate_sample_cycle = start_cycle + base_cycles.saturating_sub(2);

    let is_cli_sei = opcode == 0x58 || opcode == 0x78;
    let i_flag_for_irq = if is_cli_sei {
        cpu.get_flag(FLAG_INTERRUPT)
    } else {
        false
    };

    let is_sh =
        opcode == 0x93 || opcode == 0x9B || opcode == 0x9C || opcode == 0x9E || opcode == 0x9F;
    let dmc_saved = if is_sh {
        Some(bus.apu.save_dmc())
    } else {
        None
    };
    bus.apu.tick(base_cycles as u16);
    if bus.apu.dmc_dma_pending() {
        bus.dmc_just_fired = true;
    }

    if let Some(ref saved) = dmc_saved {
        bus.apu.restore_dmc(saved);
        bus.dmc_ticks = 0;
    }

    let cycles = TABLE[opcode as usize](cpu, bus) as u64;

    bus.cpu_cycle = start_cycle + cycles;
    bus.catch_up_ppu();

    if cycles > base_cycles {
        bus.apu.tick_without_dmc((cycles - base_cycles) as u16);
    }

    if is_sh {
        bus.apu.tick_dmc();
        let applied = 1u64 + bus.dmc_ticks as u64;
        let total = 1u64 + cycles;
        if total > applied {
            for _ in 0..(total - applied) as u16 {
                bus.apu.tick_dmc();
            }
        }
    }

    if bus.ppu.nmi_from_vblank || bus.ppu.nmi_deferred_pending {
        bus.ppu.nmi_from_vblank = false;
        bus.ppu.nmi_deferred_pending = false;
        bus.ppu.nmi_latched = false;
        let svc_start = bus.cpu_cycle;
        nmi(cpu, bus);
        bus.cpu_cycle = svc_start + 7;
        bus.catch_up_ppu();
        cycles_extra += 7;
    } else if !(if is_cli_sei {
        i_flag_for_irq
    } else {
        cpu.get_flag(FLAG_INTERRUPT)
    }) && bus.poll_irq()
    {
        let svc_start = bus.cpu_cycle;
        irq(cpu, bus);
        bus.cpu_cycle = svc_start + 7;
        bus.catch_up_ppu();
        cycles_extra += 7;
    }

    (cycles + cycles_extra as u64) as u8
}

pub fn nmi(cpu: &mut CpuRp2a03, bus: &mut Bus) {
    crate::ops::push(cpu, bus, (cpu.pc() >> 8) as u8);
    crate::ops::push(cpu, bus, cpu.pc() as u8);
    let sr = (cpu.sr() & !FLAG_BREAK) | 0x20;
    crate::ops::push(cpu, bus, sr);
    cpu.set_flag(FLAG_INTERRUPT, true);
    let lo = bus.read(0xFFFA) as u16;
    let hi = bus.read(0xFFFB) as u16;
    cpu.set_pc(lo | (hi << 8));
}

pub fn irq(cpu: &mut CpuRp2a03, bus: &mut Bus) {
    crate::ops::push(cpu, bus, (cpu.pc() >> 8) as u8);
    crate::ops::push(cpu, bus, cpu.pc() as u8);
    let sr = (cpu.sr() & !FLAG_BREAK) | 0x20;
    crate::ops::push(cpu, bus, sr);
    cpu.set_flag(FLAG_INTERRUPT, true);
    let lo = bus.read(0xFFFE) as u16;
    let hi = bus.read(0xFFFF) as u16;
    cpu.set_pc(lo | (hi << 8));
}

pub fn reset(cpu: &mut CpuRp2a03, bus: &mut Bus) {
    let lo = bus.read(0xFFFC) as u16;
    let hi = bus.read(0xFFFD) as u16;
    *cpu = CpuRp2a03::new(lo | (hi << 8));
}

pub struct Emulator {
    pub cpu: CpuRp2a03,
    pub bus: Bus,
}

impl Emulator {
    pub fn new(mapper: Mapper) -> Self {
        let mut cpu = CpuRp2a03::new(0);
        let mut bus = Bus::new(mapper);
        reset(&mut cpu, &mut bus);
        Self { cpu, bus }
    }

    #[inline]
    #[must_use]
    pub fn tick(&mut self) -> u8 {
        tick(&mut self.cpu, &mut self.bus)
    }

    pub fn reset(&mut self) {
        reset(&mut self.cpu, &mut self.bus);
    }
}

/// High-level NES cartridge runtime.
pub struct NesCore {
    pub emu: Emulator,
    pub rgba: Vec<u8>,
    pub mapper_id: u8,
    pub has_battery: bool,
    last_saved_sram: Vec<u8>,
}

impl NesCore {
    pub fn new(rom_bytes: &[u8]) -> Result<Self, rom::RomError> {
        let rom = Rom::new(rom_bytes)?;
        let mapper_id = rom.mapper_id;
        let has_battery = rom.has_battery;
        let mut emu = Emulator::new(rom.create_mapper());
        emu.bus.apu.set_sample_rate(SAMPLE_RATE);
        let last_saved_sram = if has_battery {
            emu.bus
                .mapper
                .sram()
                .map(|s| s.to_vec())
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        Ok(Self {
            emu,
            rgba: vec![0xFF; (SCREEN_W * SCREEN_H * 4) as usize],
            mapper_id,
            has_battery,
            last_saved_sram,
        })
    }

    pub fn set_pressed_mask(&mut self, pressed: u8) {
        let pad = &mut self.emu.bus.pad1;
        pad.set_a((pressed & btn::A) != 0);
        pad.set_b((pressed & btn::B) != 0);
        pad.set_select((pressed & btn::SELECT) != 0);
        pad.set_start((pressed & btn::START) != 0);
        pad.set_up((pressed & btn::UP) != 0);
        pad.set_down((pressed & btn::DOWN) != 0);
        pad.set_left((pressed & btn::LEFT) != 0);
        pad.set_right((pressed & btn::RIGHT) != 0);
    }

    pub fn set_pad2_mask(&mut self, pressed: u8) {
        let pad = &mut self.emu.bus.pad2;
        pad.set_a((pressed & btn::A) != 0);
        pad.set_b((pressed & btn::B) != 0);
        pad.set_select((pressed & btn::SELECT) != 0);
        pad.set_start((pressed & btn::START) != 0);
        pad.set_up((pressed & btn::UP) != 0);
        pad.set_down((pressed & btn::DOWN) != 0);
        pad.set_left((pressed & btn::LEFT) != 0);
        pad.set_right((pressed & btn::RIGHT) != 0);
    }

    pub fn ram_crc16(&self) -> u16 {
        let mut crc = 0xffffu16;
        for &byte in &self.emu.bus.ram[..] {
            crc ^= u16::from(byte) << 8;
            for _ in 0..8 {
                let polynomial = if crc & 0x8000 != 0 { 0x1021 } else { 0 };
                crc = (crc << 1) ^ polynomial;
            }
        }
        crc
    }

    pub fn step_frame(&mut self, palette_idx: usize) {
        let mut cycles = 0u64;
        while !self.emu.bus.ppu.frame_complete && cycles < MAX_CYCLES_PER_FRAME {
            cycles += u64::from(self.emu.tick());
        }
        self.emu.bus.ppu.frame_complete = false;

        let pal = select_palette(palette_idx);
        for (&idx, out) in self
            .emu
            .bus
            .ppu
            .frame
            .iter()
            .zip(self.rgba.chunks_exact_mut(4))
        {
            let rgb = pal[(idx & 0x3F) as usize];
            out[0] = ((rgb >> 16) & 0xFF) as u8;
            out[1] = ((rgb >> 8) & 0xFF) as u8;
            out[2] = (rgb & 0xFF) as u8;
            out[3] = 0xFF;
        }
    }

    pub fn framebuffer_rgba(&self, crop_overscan: bool) -> (u32, u32, Vec<u8>) {
        if crop_overscan {
            let row_bytes = (SCREEN_W * 4) as usize;
            let start = (CROP_TOP_LINES as usize) * row_bytes;
            let end = ((SCREEN_H - CROP_BOTTOM_LINES) as usize) * row_bytes;
            (SCREEN_W, CROPPED_SCREEN_H, self.rgba[start..end].to_vec())
        } else {
            (SCREEN_W, SCREEN_H, self.rgba.clone())
        }
    }

    pub fn audio_samples(&self) -> &[i16] {
        let n = self
            .emu
            .bus
            .apu
            .sample_count
            .min(self.emu.bus.apu.audio_samples.len());
        &self.emu.bus.apu.audio_samples[..n]
    }

    pub fn clear_audio(&mut self) {
        self.emu.bus.apu.sample_count = 0;
    }

    pub fn load_save(&mut self, data: &[u8]) {
        if data.is_empty() {
            return;
        }
        self.emu.bus.mapper.load_sram(data);
        if let Some(sram) = self.emu.bus.mapper.sram() {
            self.last_saved_sram = sram.to_vec();
        }
    }

    pub fn take_dirty_save(&mut self) -> Option<&[u8]> {
        if !self.has_battery {
            return None;
        }
        let sram = self.emu.bus.mapper.sram()?;
        if sram.is_empty() || sram == self.last_saved_sram.as_slice() {
            return None;
        }
        self.last_saved_sram.clear();
        self.last_saved_sram.extend_from_slice(sram);
        Some(sram)
    }
}
