#[path = "roms/age/catalog.rs"]
mod age;
#[path = "roms/bundled/catalog.rs"]
mod bundled;
pub mod common;
#[path = "roms/gambatte/catalog.rs"]
mod gambatte;
#[path = "roms/gbmicrotest/catalog.rs"]
mod gbmicrotest;
#[path = "roms/mooneye/catalog.rs"]
mod mooneye;
#[path = "common/mooneye.rs"]
mod mooneye_runner;
#[path = "roms/shootout/catalog.rs"]
mod shootout;
#[path = "roms/wilbertpol/catalog.rs"]
mod wilbertpol;

fn main() {
    let mut trials = Vec::new();
    trials.extend(gambatte::trials());
    trials.extend(gbmicrotest::trials());
    trials.extend(bundled::trials());
    trials.extend(age::trials());
    trials.extend(shootout::trials());
    trials.extend(mooneye::trials());
    trials.extend(wilbertpol::trials());
    let mut args = libtest_mimic::Arguments::from_args();
    if args.test_threads.is_none() {
        args.test_threads = std::env::var("RUST_TEST_THREADS").ok().map(|value| {
            value
                .parse::<std::num::NonZeroUsize>()
                .expect("RUST_TEST_THREADS must be a positive integer")
                .get()
        });
    }
    libtest_mimic::run(&args, trials).exit();
}
