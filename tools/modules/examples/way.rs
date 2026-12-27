use oxiflipper_pack::{built, stack::Stack};
fn main() {
    let root = std::env::current_dir().unwrap();
    for name in std::env::args().skip(1) {
        let file = std::fs::read(root.join("target/apps/at-0").join(format!("oxiflipper_{name}"))).unwrap();
        let program = built::Program::read(&file, &root).unwrap();
        let stack = Stack::of(&program, |f| f.name.ends_with("core::panicking::panic_fmt"));
        let name_of = |at: u64| program.functions.iter().find(|f| f.address == at).map(|f| f.name.clone()).unwrap_or_default();
        let show = |at: u64| {
            for (at, bytes) in stack.way(at) { if bytes > 60 { let n = name_of(at); println!("  {bytes:6} {}", &n[..n.len().min(170)]); } }
        };
        let start = program.functions.iter().filter(|f| f.name.ends_with(".app")).max_by_key(|f| stack.from(f.address).bytes).unwrap();
        println!("== {name} start {}", stack.from(start.address).bytes);
        show(start.address);
        let mut pointed: Vec<_> = program.functions.iter().filter(|f| !stack.is_called(f.address) && !f.name.ends_with(".app")).collect();
        pointed.sort_by_key(|f| std::cmp::Reverse(stack.from(f.address).bytes));
        for f in pointed.iter().take(2) { println!(" pointed {}", stack.from(f.address).bytes); show(f.address); }
    }
}
