use vibe_emu_core::hardware::Model;

fn run_single(name: &str, frames: u32, digest: &str) {
    super::sound::check(Model::default(), name, frames, digest);
}

#[test]
fn dmg_sound_01_registers() {
    run_single(
        "01-registers.gb",
        120,
        "3f464fe595e07a4d0b1cf1d6cfb59e50d5b9de03d95ec5b422b0dcd46b987f87",
    );
}

#[test]
fn dmg_sound_02_len_ctr() {
    // This ROM takes longer than 2 seconds to settle on its final PASS/FAIL screen.
    run_single(
        "02-len ctr.gb",
        800,
        "b290a90b8479c40dede7649d46f8d905d0cd3642eb489d76d326940a1ef49a59",
    );
}

#[test]
fn dmg_sound_03_trigger() {
    run_single(
        "03-trigger.gb",
        1200,
        "cfaf99ee45f9e6ea106d2727ea7032a2a33a331f9ba252b4684a5fd0f4df81dd",
    );
}

#[test]
fn dmg_sound_04_sweep() {
    run_single(
        "04-sweep.gb",
        120,
        "87d18b1e9012d8b0fb58ebc5d7b15e4898247a84df4f52b37cc4002d02a21b22",
    );
}

#[test]
fn dmg_sound_05_sweep_details() {
    run_single(
        "05-sweep details.gb",
        120,
        "52772563d21c790f78bb256260de8d3ffd0265276287ad94f44687ca3653f578",
    );
}

#[test]
fn dmg_sound_06_overflow_on_trigger() {
    run_single(
        "06-overflow on trigger.gb",
        120,
        "8b967a5a4f34aa83f7f34a313a0033e6daf139c7ad8cd22ec026905f92514cc1",
    );
}

#[test]
fn dmg_sound_07_len_sweep_period_sync() {
    run_single(
        "07-len sweep period sync.gb",
        120,
        "2e2e61495de359a74146ce8bbec944153bf49744fe08096887b375f2f09c3204",
    );
}

#[test]
fn dmg_sound_08_len_ctr_during_power() {
    run_single(
        "08-len ctr during power.gb",
        120,
        "cbb507ca050588678ca61af3a9d2369a15bdbce706e6ad7c7d565d3af3f07043",
    );
}

#[test]
fn dmg_sound_09_wave_read_while_on() {
    run_single(
        "09-wave read while on.gb",
        120,
        "2011cf67b5a7578d5574ae13bbb1d72c11a1a68d6ebc9c2f8e3b8d568762c177",
    );
}

#[test]
fn dmg_sound_10_wave_trigger_while_on() {
    run_single(
        "10-wave trigger while on.gb",
        300,
        "d9821d828419549bce2ed1af09c83f3cb16674c66898f13bbef8f1c61f34a586",
    );
}

#[test]
fn dmg_sound_11_regs_after_power() {
    run_single(
        "11-regs after power.gb",
        120,
        "245561c3e922dd93bd107895e462b37c2cacdba0f726afd46ecebf8b5f63a609",
    );
}

#[test]
fn dmg_sound_12_wave_write_while_on() {
    run_single(
        "12-wave write while on.gb",
        300,
        "8e77a752067a29cad78f93747c74453a4e57839009be0e3798370a95cd737101",
    );
}
