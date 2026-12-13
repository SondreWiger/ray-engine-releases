//! Prints the ship demo rig as JSON, the format a rig file is saved in.
//!
//!     cargo run --example dump_rig > rigs/ship_demo.json
fn main() {
    println!("{}", serde_json::to_string_pretty(&ray_stage::Rig::ship_demo()).unwrap());
}
