use nes_emu::{NesCore, SCREEN_H, SCREEN_W, btn, rom::Rom};

#[test]
fn nrom_runs_a_synthetic_loop_and_drains_audio() {
    let mut data = vec![0; 16 + 0x4000];
    data[..5].copy_from_slice(b"NES\x1a\x01");
    // INC $00, JMP $8000, with reset vector at $fffc.
    data[16..21].copy_from_slice(&[0xe6, 0, 0x4c, 0, 0x80]);
    data[16 + 0x3ffd] = 0x80;
    let mut core = NesCore::new(&data).unwrap();
    core.set_pressed_mask(btn::START);
    core.set_pad2_mask(btn::A);
    for _ in 0..3 {
        core.step_frame(0);
    }
    let (w, h, frame) = core.framebuffer_rgba(false);
    assert_eq!((w, h), (SCREEN_W, SCREEN_H));
    assert_eq!(frame.len(), (w * h * 4) as usize);
    assert!(!core.audio_samples().is_empty());
    core.clear_audio();
    assert!(core.audio_samples().is_empty());
    let crc = core.ram_crc16();
    core.emu.bus.ram[0] ^= 1;
    assert_ne!(core.ram_crc16(), crc);
}

#[test]
fn truncated_trainer_and_missing_chr_offset_are_errors() {
    let mut header = [0u8; 16];
    header[..7].copy_from_slice(b"NES\x1a\x01\x00\x04");
    assert!(Rom::new(&header).is_err());
    header[6] = 0;
    header[5] = 1;
    assert!(Rom::new(&header).is_err());
}
