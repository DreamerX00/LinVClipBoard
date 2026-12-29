//! Manual-test helper: act as "another application" that copies something.
//!
//!   cargo run -p clipd --example clipset -- text "hello"
//!   cargo run -p clipd --example clipset -- html "<b>hi</b>" "hi"
//!   cargo run -p clipd --example clipset -- image WIDTH HEIGHT [seed]
//!   cargo run -p clipd --example clipset -- files /abs/a /abs/b
//!   cargo run -p clipd --example clipset -- get-text | get-image-size
//!
//! On X11/Wayland the clipboard content lives in the process that set it, so
//! the setter commands keep running for `CLIPSET_HOLD_MS` (default 4000).

use std::borrow::Cow;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut clipboard = arboard::Clipboard::new().expect("clipboard");
    let hold = || {
        let ms = std::env::var("CLIPSET_HOLD_MS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(4000);
        std::thread::sleep(std::time::Duration::from_millis(ms));
    };

    match args.first().map(String::as_str) {
        Some("text") => {
            clipboard.set_text(args[1].clone()).expect("set text");
            hold();
        }
        Some("html") => {
            clipboard
                .set_html(args[1].clone(), args.get(2).cloned())
                .expect("set html");
            hold();
        }
        Some("image") => {
            let width: usize = args[1].parse().expect("width");
            let height: usize = args[2].parse().expect("height");
            let seed: u8 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(0);
            let mut bytes = vec![0u8; width * height * 4];
            let (pixels, _) = bytes.as_chunks_mut::<4>();
            for (i, px) in pixels.iter_mut().enumerate() {
                let (x, y) = (i % width, i / width);
                *px = [(x as u8) ^ seed, (y as u8).wrapping_add(seed), seed, 255];
            }
            clipboard
                .set_image(arboard::ImageData {
                    width,
                    height,
                    bytes: Cow::Owned(bytes),
                })
                .expect("set image");
            hold();
        }
        Some("files") => {
            clipboard.set().file_list(&args[1..]).expect("set files");
            hold();
        }
        Some("get-text") => println!("{}", clipboard.get_text().unwrap_or_default()),
        Some("get-html") => println!("{}", clipboard.get().html().unwrap_or_default()),
        Some("get-files") => println!("{:?}", clipboard.get().file_list().unwrap_or_default()),
        Some("get-image-size") => match clipboard.get_image() {
            Ok(img) => println!("{}x{}", img.width, img.height),
            Err(e) => println!("no image: {e}"),
        },
        _ => eprintln!(
            "usage: clipset text|html|image|files|get-text|get-html|get-files|get-image-size …"
        ),
    }
}
