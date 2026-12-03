use std::fs::File;
use std::io::Read;
mod emulator;

use crate::emulator::display::Display;
use sdl2::event::Event;

/// Headless Blargg-protocol runner: `--headless <rom>`.
/// Exit codes: 0 pass, 1 fail, 2 timeout, 3 no $6000 signature (screen-only ROM).
fn run_headless(path: &str) -> i32 {
    let rom = std::fs::read(path).expect("Failed to read ROM file");
    let mut cpu = emulator::cpu::CPU::new();
    let mut bus = emulator::bus::Bus::new();
    bus.load_rom(&rom);
    cpu.reset(&mut bus);

    let (mut frames, mut saw_sig, mut reset_wait) = (0u32, false, 0u32);
    while frames < 60 * 60 {
        if bus.poll_nmi() {
            cpu.handle_interrupts(&mut bus, 0);
            continue;
        }
        if cpu.irq && !cpu.registers.interrupt_disable {
            cpu.handle_interrupts(&mut bus, 1);
            continue;
        }
        let op = cpu.fetch(&mut bus);
        cpu.execute(op, &mut bus);

        if bus.ppu.frame_complete {
            bus.ppu.frame_complete = false;
            frames += 1;
            let sig = [bus.read(0x6001), bus.read(0x6002), bus.read(0x6003)] == [0xDE, 0xB0, 0x61];
            if !sig {
                continue;
            }
            saw_sig = true;
            match bus.read(0x6000) {
                0x80 => {}
                0x81 => {
                    reset_wait += 1;
                    if reset_wait >= 8 {
                        cpu.reset(&mut bus);
                        reset_wait = 0;
                    }
                }
                code => {
                    let mut text = String::new();
                    for a in 0x6004u16..0x7000 {
                        let b = bus.read(a);
                        if b == 0 {
                            break;
                        }
                        text.push(if b == b'\n' { ' ' } else { b as char });
                    }
                    println!("RESULT {} {}", code, text.trim());
                    return if code == 0 { 0 } else { 1 };
                }
            }
        }
    }
    println!("RESULT {}", if saw_sig { "TIMEOUT" } else { "NOSIG" });
    if saw_sig { 2 } else { 3 }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() == 3 && args[1] == "--headless" {
        std::process::exit(run_headless(&args[2]));
    }

    let mut emulator = emulator::Emulator::new();
    let mut event_pump = emulator.display.sdl.event_pump().unwrap();

    let mut file = File::open("games/tetris.nes").expect("Failed to open ROM file");
    let mut rom_buffer = Vec::new();
    file.read_to_end(&mut rom_buffer)
        .expect("Failed to read ROM data");

    if rom_buffer.len() > 16 {
        emulator.bus.load_rom(&rom_buffer);
    } else {
        panic!("ROM file is too small to contain a valid iNES header!");
    }

    emulator.cpu.reset(&mut emulator.bus);

    println!("Starting Emulator");
    let mut running = true;

    let mut canvas = emulator.display.canvas;
    let texture_creator = emulator.display.texture_creator;
    let mut frame_texture = Display::create_frame_texture(&texture_creator);

    while running {
        // poll events every iteration, regardless of frame timing
        for event in event_pump.poll_iter() {
            match event {
                Event::Quit { .. } => {
                    running = false;
                }
                Event::KeyDown {
                    keycode: Some(key), ..
                } => {
                    emulator.bus.input.press(key);
                }
                Event::KeyUp {
                    keycode: Some(key), ..
                } => {
                    emulator.bus.input.release(key);
                }
                _ => {}
            }
        }

        if emulator.bus.poll_nmi() {
            emulator.cpu.handle_interrupts(&mut emulator.bus, 0);
            continue;
        }

        if emulator.cpu.irq && !emulator.cpu.registers.interrupt_disable {
            emulator.cpu.handle_interrupts(&mut emulator.bus, 1);
            continue;
        }

        let opcode = emulator.cpu.fetch(&mut emulator.bus);
        emulator.cpu.execute(opcode, &mut emulator.bus);

        if emulator.bus.ppu.frame_complete {
            emulator.bus.ppu.frame_complete = false;

            let mut distinct = std::collections::HashSet::new();
            for &px in emulator.bus.ppu.frame_buffer.iter() {
                distinct.insert(px);
            }

            Display::render_frame(
                &mut canvas,
                &mut frame_texture,
                &emulator.bus.ppu.frame_buffer,
            );
        }
    }
}
