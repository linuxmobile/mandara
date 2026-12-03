//! Temporary: dumps the screen as raw RGBA for the harness.
fn main() {
    let capture = mandara_services::screencopy::capture_all().expect("capture").remove(0);
    std::fs::write("/tmp/mv1/shot.raw", &capture.rgba).expect("write");
    println!("{}x{}", capture.width, capture.height);
}
