//! Hardware profiles used by ROMs with published cross-model expectations.
use vibe_emu_core::hardware::{CgbRevision as Cgb, DmgRevision as Dmg, Model};

pub const ALL: [(Model, &str); 15] = [
    (Model::Dmg(Dmg::Rev0), "dmg0"),
    (Model::Dmg(Dmg::RevA), "dmgA"),
    (Model::Dmg(Dmg::RevB), "dmgB"),
    (Model::Dmg(Dmg::RevC), "dmgC"),
    (Model::Mgb, "mgb"),
    (Model::Sgb, "sgb"),
    (Model::Sgb2, "sgb2"),
    (Model::Cgb(Cgb::Rev0), "cgb0"),
    (Model::Cgb(Cgb::RevA), "cgbA"),
    (Model::Cgb(Cgb::RevB), "cgbB"),
    (Model::Cgb(Cgb::RevC), "cgbC"),
    (Model::Cgb(Cgb::RevD), "cgbD"),
    (Model::Cgb(Cgb::RevE), "cgbE"),
    (Model::Agb0, "agb0"),
    (Model::Agb, "agb"),
];
