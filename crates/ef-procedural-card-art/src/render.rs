//! Compact, self-contained, XML-escaped procedural SVG renderer (`viewBox="0 0 320 200"`).

use std::fmt::Write as _;

use crate::model::{ArtSubjectKind, CardArtSpec, PlanetaryBackdrop};

/// Default art window width matching `ef-card-renderer-core`.
pub const ART_VIEWBOX_WIDTH: u32 = 320;
/// Default art window height matching `ef-card-renderer-core`.
pub const ART_VIEWBOX_HEIGHT: u32 = 200;
/// Hard byte-size ceiling per generated SVG illustration.
pub const MAX_SVG_BYTES: usize = 4096;
/// Maximum Unicode scalar values emitted inside an SVG `<title>` element.
pub const MAX_SVG_TITLE_CHARS: usize = 96;
/// Maximum XML-escaped UTF-8 bytes emitted inside an SVG `<title>` element.
pub const MAX_SVG_TITLE_ESCAPED_BYTES: usize = 192;

fn is_xml_disallowed_or_invisible(ch: char) -> bool {
    ef_core::spoiler_norm::is_xml_disallowed_or_invisible_char(ch)
}

/// Escapes all five XML special characters (`&`, `<`, `>`, `"`, `'`) and drops
/// control and invisible/bidi format characters forbidden or unsafe in XML 1.0.
#[must_use]
pub fn escape_xml(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        if !is_xml_disallowed_or_invisible(ch) {
            push_escaped_xml_char(&mut out, ch);
        }
    }
    out
}

fn push_escaped_xml_char(out: &mut String, ch: char) {
    match ch {
        '&' => out.push_str("&amp;"),
        '<' => out.push_str("&lt;"),
        '>' => out.push_str("&gt;"),
        '"' => out.push_str("&quot;"),
        '\'' => out.push_str("&apos;"),
        other => out.push(other),
    }
}

fn escaped_xml_char_len(ch: char) -> usize {
    match ch {
        '&' => 5,
        '<' | '>' => 4,
        '"' | '\'' => 6,
        other => other.len_utf8(),
    }
}

/// XML-escapes `input` while truncating cleanly on UTF-8 character boundaries to
/// fit within both `max_chars` and `max_escaped_bytes` without splitting entities.
fn escape_xml_truncated(input: &str, max_chars: usize, max_escaped_bytes: usize) -> String {
    let mut out = String::with_capacity(input.len().min(max_escaped_bytes));
    for ch in input
        .chars()
        .filter(|&c| !is_xml_disallowed_or_invisible(c))
        .take(max_chars)
    {
        let add_len = escaped_xml_char_len(ch);
        if out.len().saturating_add(add_len) > max_escaped_bytes {
            break;
        }
        push_escaped_xml_char(&mut out, ch);
    }
    out
}

/// Renders a deterministic, digest-scoped, self-contained SVG illustration (`320x200`)
/// suitable for embedding directly inside `ef-card-renderer-core`'s art window.
#[must_use]
pub fn generate_card_art_svg(spec: &CardArtSpec) -> String {
    let p = &spec.palette;
    let id = format!("a{:016x}", spec.digest_fnv1a);
    let title_esc =
        escape_xml_truncated(&spec.name, MAX_SVG_TITLE_CHARS, MAX_SVG_TITLE_ESCAPED_BYTES);
    let subj_esc = escape_xml(spec.subject.key());
    let bg_esc = escape_xml(spec.backdrop.key());
    let sky_top = p.sky_top.hex();
    let sky_bot = p.sky_bottom.hex();
    let neb = p.nebula.hex();
    let hor = p.horizon.hex();
    let acc = p.accent.hex();
    let sec = p.secondary.hex();
    let sil = p.silhouette.hex();
    let hi = p.highlight.hex();

    let glow_cx = 36 + (spec.seed % 29); // 36..=64%
    let neb_cx = 40 + ((spec.seed >> 6) % 240); // 40..=279
    let neb_cy = 34 + ((spec.seed >> 14) % 72); // 34..=105
    let neb_rx = 78 + ((spec.seed >> 22) % 44); // 78..=121
    let neb_ry = 34 + ((spec.seed >> 28) % 24); // 34..=57

    let mut s = String::with_capacity(2800);
    let _ = writeln!(
        s,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 320 200\" width=\"320\" height=\"200\" data-subject=\"{subj_esc}\" data-backdrop=\"{bg_esc}\" data-digest=\"{:016x}\">",
        spec.digest_fnv1a
    );
    let _ = writeln!(s, "<title>{title_esc}</title>");
    let _ = write!(
        s,
        "<defs>\
<linearGradient id=\"{id}-sky\" x1=\"0\" y1=\"0\" x2=\"0\" y2=\"1\"><stop offset=\"0%\" stop-color=\"{sky_top}\"/><stop offset=\"100%\" stop-color=\"{sky_bot}\"/></linearGradient>\
<radialGradient id=\"{id}-glow\" cx=\"{glow_cx}%\" cy=\"46%\" r=\"58%\"><stop offset=\"0%\" stop-color=\"{acc}\" stop-opacity=\".68\"/><stop offset=\"55%\" stop-color=\"{neb}\" stop-opacity=\".22\"/><stop offset=\"100%\" stop-color=\"{sky_top}\" stop-opacity=\"0\"/></radialGradient>\
<linearGradient id=\"{id}-sub\" x1=\"0\" y1=\"0\" x2=\"1\" y2=\"1\"><stop offset=\"0%\" stop-color=\"{hi}\"/><stop offset=\"55%\" stop-color=\"{acc}\"/><stop offset=\"100%\" stop-color=\"{sec}\"/></linearGradient>\
<clipPath id=\"{id}-clip\"><rect width=\"320\" height=\"200\"/></clipPath>\
</defs>"
    );

    let _ = write!(s, "\n<g clip-path=\"url(#{id}-clip)\">");
    // Sky, nebula wash, and seeded starfield.
    let _ = write!(
        s,
        "<rect width=\"320\" height=\"200\" fill=\"url(#{id}-sky)\"/>\
<ellipse cx=\"{neb_cx}\" cy=\"{neb_cy}\" rx=\"{neb_rx}\" ry=\"{neb_ry}\" fill=\"{neb}\" fill-opacity=\".22\"/>\
<rect width=\"320\" height=\"200\" fill=\"url(#{id}-glow)\"/>"
    );
    emit_starfield(&mut s, spec, &hi);

    // Layer 1: Planetary backdrop.
    emit_backdrop(
        &mut s,
        spec.backdrop,
        spec.ridge_seed,
        &hor,
        &sil,
        &acc,
        &hi,
        &sec,
    );

    // Layer 2: Central subject motif.
    emit_subject(
        &mut s,
        spec.subject,
        &id,
        spec.ridge_seed,
        spec.accent_angle_deg,
        &acc,
        &sec,
        &sil,
        &hi,
        &hor,
    );

    // Subtle atmospheric horizon band and hairline vignette frame.
    let _ = write!(
        s,
        "<rect y=\"188\" width=\"320\" height=\"12\" fill=\"{sil}\" fill-opacity=\".42\"/>\
<rect x=\"1\" y=\"1\" width=\"318\" height=\"198\" fill=\"none\" stroke=\"{hi}\" stroke-opacity=\".22\"/>"
    );
    let _ = writeln!(s, "</g>\n</svg>");
    s
}

fn emit_starfield(s: &mut String, spec: &CardArtSpec, hi: &str) {
    let mut x = spec.seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 0x517c_c1b7_2722_0a95;
    let count = spec.star_count.clamp(6, 14);
    for i in 0..count {
        x = x
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let sx = 12 + ((x >> 16) % 296);
        let sy = 8 + ((x >> 32) % 108);
        let r_t = 7 + ((x >> 48) % 12); // 0.7..=1.8
        let op = 45 + ((x >> 8) % 50); // .45..=.94
        if i % 4 == 0 {
            let _ = write!(
                s,
                "<circle cx=\"{sx}\" cy=\"{sy}\" r=\"{}.{}\" fill=\"{hi}\" fill-opacity=\".{op}\"/>",
                r_t / 10,
                r_t % 10
            );
            // Tiny 4-point star glint on brightest stars.
            let _ = write!(
                s,
                "<path d=\"M{sx} {}v8M{} {sy}h8\" stroke=\"{hi}\" stroke-opacity=\".5\" stroke-width=\".8\"/>",
                sy - 4,
                sx - 4
            );
        } else {
            let _ = write!(
                s,
                "<circle cx=\"{sx}\" cy=\"{sy}\" r=\"{}.{}\" fill=\"{hi}\" fill-opacity=\".{op}\"/>",
                r_t / 10,
                r_t % 10
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_backdrop(
    s: &mut String,
    backdrop: PlanetaryBackdrop,
    rseed: u32,
    hor: &str,
    sil: &str,
    acc: &str,
    hi: &str,
    sec: &str,
) {
    let shift = (rseed % 21) as i32 - 10;
    let p1 = 128 + ((rseed >> 3) % 18) as i32;
    let p2 = 114 + ((rseed >> 7) % 22) as i32;
    let p3 = 132 + ((rseed >> 11) % 16) as i32;
    match backdrop {
        PlanetaryBackdrop::HertaSpaceStation => {
            // Sweeping orbital station ring, docked bays, and planet limb.
            let _ = write!(
                s,
                "<circle cx=\"{}\" cy=\"228\" r=\"150\" fill=\"none\" stroke=\"{acc}\" stroke-opacity=\".36\" stroke-width=\"3\"/>\
<ellipse cx=\"160\" cy=\"112\" rx=\"138\" ry=\"24\" fill=\"none\" stroke=\"{hi}\" stroke-opacity=\".28\" stroke-width=\"1.4\"/>\
<path d=\"M0 172h58l14-26h26l8-18h20l8 18h104l8-18h18l8 18h48v54H0z\" fill=\"{sil}\" fill-opacity=\".74\"/>\
<path d=\"M82 146h156\" stroke=\"{sec}\" stroke-opacity=\".45\" stroke-width=\"1.5\"/>",
                160 + shift
            );
        }
        PlanetaryBackdrop::BelobogJarilo => {
            // Snowbound mountain ridges and tiered amber citadel spires.
            let _ = write!(
                s,
                "<path d=\"M0 156L48 {p1}L98 148L160 {p2}L222 146L276 {p3}L320 152V200H0z\" fill=\"{hor}\" fill-opacity=\".55\"/>\
<path d=\"M24 176l8-46 8 46M274 174l10-52 10 52M0 178L72 162L160 174L248 158L320 176V200H0z\" fill=\"{sil}\" fill-opacity=\".78\"/>\
<circle cx=\"{}\" cy=\"44\" r=\"18\" fill=\"{hi}\" fill-opacity=\".26\"/>",
                238 + shift
            );
        }
        PlanetaryBackdrop::XianzhouLuofu => {
            // Layered misty crags, floating cloud ribbons, and distant pagoda eaves.
            let _ = write!(
                s,
                "<path d=\"M0 154Q78 {p2} 160 152T320 144V200H0z\" fill=\"{hor}\" fill-opacity=\".48\"/>\
<path d=\"M22 138c26-10 56-10 82 0M214 128c28-10 58-10 86 0\" fill=\"none\" stroke=\"{hi}\" stroke-opacity=\".36\" stroke-width=\"2\" stroke-linecap=\"round\"/>\
<path d=\"M40 168h36l-6-10h-24zM46 158h24l-4-8h-16zM244 166h38l-6-10h-26zM250 156h26l-4-8h-18z\" fill=\"{sil}\" fill-opacity=\".72\"/>\
<path d=\"M0 176Q100 160 200 176T320 168V200H0z\" fill=\"{sil}\" fill-opacity=\".78\"/>"
            );
        }
        PlanetaryBackdrop::PenaconyReverie => {
            // Art-deco arches, clockwork rim, and dream-city skyline.
            let _ = write!(
                s,
                "<circle cx=\"160\" cy=\"104\" r=\"68\" fill=\"none\" stroke=\"{acc}\" stroke-opacity=\".24\" stroke-width=\"1.8\" stroke-dasharray=\"6 5\"/>\
<path d=\"M0 200V148h24v-20h18v20h20v-32h22v32h148v-28h20v28h24v-18h18v18h26V200z\" fill=\"{sil}\" fill-opacity=\".72\"/>\
<path d=\"M16 144Q160 88 304 144\" fill=\"none\" stroke=\"{hi}\" stroke-opacity=\".26\" stroke-width=\"1.3\"/>"
            );
        }
        PlanetaryBackdrop::AmphoreusFlame => {
            // Broken marble columns, volcanic caldera arc, and rising ember sun.
            let _ = write!(
                s,
                "<circle cx=\"{}\" cy=\"126\" r=\"40\" fill=\"{sec}\" fill-opacity=\".28\"/>\
<path d=\"M0 158L66 {p1}L132 154L194 {p2}L264 144L320 158V200H0z\" fill=\"{hor}\" fill-opacity=\".58\"/>\
<path d=\"M30 200v-62h12v62M50 200v-44h10v44M262 200v-56h12v56M282 200v-38h10v38\" fill=\"{sil}\" fill-opacity=\".76\"/>\
<path d=\"M0 180L110 164L210 176L320 162V200H0z\" fill=\"{sil}\" fill-opacity=\".8\"/>",
                160 + shift
            );
        }
        PlanetaryBackdrop::AstralCosmos => {
            // Sweeping star-rail track arcs and distant twin planets.
            let _ = write!(
                s,
                "<circle cx=\"{}\" cy=\"50\" r=\"16\" fill=\"{acc}\" fill-opacity=\".26\"/>\
<ellipse cx=\"{}\" cy=\"50\" rx=\"28\" ry=\"6\" fill=\"none\" stroke=\"{hi}\" stroke-opacity=\".34\" stroke-width=\"1.2\" transform=\"rotate(-14 {} 50)\"/>\
<path d=\"M-10 190Q160 92 330 164\" fill=\"none\" stroke=\"{hi}\" stroke-opacity=\".34\" stroke-width=\"1.6\"/>\
<path d=\"M-10 198Q160 104 330 176\" fill=\"none\" stroke=\"{acc}\" stroke-opacity=\".38\" stroke-width=\"1.2\"/>\
<path d=\"M0 178L94 166L180 174L270 160L320 172V200H0z\" fill=\"{sil}\" fill-opacity=\".72\"/>",
                68 + shift,
                68 + shift,
                68 + shift
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_subject(
    s: &mut String,
    subject: ArtSubjectKind,
    id: &str,
    rseed: u32,
    angle: i16,
    acc: &str,
    sec: &str,
    sil: &str,
    hi: &str,
    hor: &str,
) {
    let dx = (rseed % 17) as i32 - 8;
    let cx = 160 + dx;
    match subject {
        ArtSubjectKind::Plains => {
            // Sunlit golden horizon rays and cathedral arch spires.
            let _ = write!(
                s,
                "<circle cx=\"{cx}\" cy=\"112\" r=\"30\" fill=\"url(#{id}-sub)\"/>\
<path d=\"M{cx} 112L66 20M{cx} 112L118 8M{cx} 112L202 8M{cx} 112L254 20\" stroke=\"{hi}\" stroke-opacity=\".34\" stroke-width=\"6\"/>\
<path d=\"M118 168v-42l14-26 14 26v42M146 168v-64l14-34 14 34v64M174 168v-42l14-26 14 26v42\" fill=\"{sil}\" stroke=\"{hi}\" stroke-opacity=\".45\"/>"
            );
        }
        ArtSubjectKind::Island => {
            // Tidal sapphire spire & concentric water ripples.
            let _ = write!(
                s,
                "<ellipse cx=\"{cx}\" cy=\"166\" rx=\"92\" ry=\"14\" fill=\"none\" stroke=\"{hi}\" stroke-opacity=\".42\" stroke-width=\"1.4\"/>\
<ellipse cx=\"{cx}\" cy=\"166\" rx=\"58\" ry=\"9\" fill=\"none\" stroke=\"{acc}\" stroke-opacity=\".65\" stroke-width=\"1.6\"/>\
<path d=\"M{cx} 28L{} 102L{} 168H{}L{} 102z\" fill=\"url(#{id}-sub)\" fill-opacity=\".92\" stroke=\"{hi}\" stroke-width=\"1.2\"/>\
<circle cx=\"{cx}\" cy=\"92\" r=\"40\" fill=\"none\" stroke=\"{hi}\" stroke-opacity=\".32\" stroke-width=\"1.3\"/>",
                cx + 22,
                cx + 34,
                cx - 34,
                cx - 22
            );
        }
        ArtSubjectKind::Swamp => {
            // Lunar obsidian monolith, twisted marsh arches, and rising mist.
            let _ = write!(
                s,
                "<circle cx=\"{cx}\" cy=\"64\" r=\"26\" fill=\"{hi}\" fill-opacity=\".82\"/>\
<circle cx=\"{}\" cy=\"58\" r=\"22\" fill=\"{sil}\" fill-opacity=\".92\"/>\
<path d=\"M{cx} 174l-16-66 16-32 16 32z\" fill=\"{sil}\" stroke=\"{acc}\" stroke-width=\"1.4\"/>\
<path d=\"M72 174q28-32 54-10M194 164q26-24 54 10\" fill=\"none\" stroke=\"{sec}\" stroke-opacity=\".52\" stroke-width=\"2.2\"/>\
<ellipse cx=\"160\" cy=\"172\" rx=\"126\" ry=\"12\" fill=\"{acc}\" fill-opacity=\".18\"/>",
                cx + 10
            );
        }
        ArtSubjectKind::Mountain => {
            // Jagged crimson volcanic twin peaks and plasma eruption plume.
            let _ = write!(
                s,
                "<path d=\"M{cx} 86Q{} 50 {} 28Q{cx} 54 {} 86z\" fill=\"{acc}\" fill-opacity=\".68\"/>\
<path d=\"M56 176L114 96L146 138L{cx} 68L198 134L226 98L276 176z\" fill=\"{sil}\" stroke=\"{sec}\" stroke-width=\"1.3\"/>\
<path d=\"M{cx} 68L{} 118L{} 108L{} 164\" fill=\"none\" stroke=\"{hi}\" stroke-width=\"2.2\" stroke-opacity=\".85\"/>",
                cx - 18,
                cx - 4,
                cx + 16,
                cx - 8,
                cx + 10,
                cx - 2
            );
        }
        ArtSubjectKind::Forest => {
            // Ambrosial Arbor canopy layers, trunk, and dappled sunbeams.
            let _ = write!(
                s,
                "<path d=\"M160 12L96 156M160 12L224 156\" stroke=\"{sec}\" stroke-opacity=\".24\" stroke-width=\"16\"/>\
<path d=\"M{} 178L{} 124L{} 106L{} 124L{} 178z\" fill=\"{sil}\"/>\
<circle cx=\"{cx}\" cy=\"84\" r=\"40\" fill=\"{acc}\" fill-opacity=\".72\"/>\
<circle cx=\"{}\" cy=\"96\" r=\"30\" fill=\"{hor}\" fill-opacity=\".82\"/>\
<circle cx=\"{}\" cy=\"98\" r=\"28\" fill=\"{sec}\" fill-opacity=\".66\"/>\
<circle cx=\"{cx}\" cy=\"78\" r=\"20\" fill=\"{hi}\" fill-opacity=\".52\"/>",
                cx - 12,
                cx - 8,
                cx,
                cx + 8,
                cx + 12,
                cx - 32,
                cx + 34
            );
        }
        ArtSubjectKind::CommandTower => {
            // Starry citadel beacon rising through concentric orbital rings.
            let _ = write!(
                s,
                "<ellipse cx=\"{cx}\" cy=\"68\" rx=\"72\" ry=\"16\" fill=\"none\" stroke=\"{sec}\" stroke-opacity=\".58\" stroke-width=\"1.5\" transform=\"rotate({angle} {cx} 68)\"/>\
<path d=\"M{cx} 26L{} 174H{}z\" fill=\"url(#{id}-sub)\" fill-opacity=\".88\" stroke=\"{hi}\" stroke-width=\"1.2\"/>\
<circle cx=\"{cx}\" cy=\"62\" r=\"10\" fill=\"{hi}\"/>\
<path d=\"M{cx} 18V106M{} 62h88\" stroke=\"{hi}\" stroke-opacity=\".55\" stroke-width=\"1.3\"/>",
                cx + 22,
                cx - 22,
                cx - 44
            );
        }
        ArtSubjectKind::DualOrSanctuaryLand => {
            // Split-horizon dual-color skyline bridged by a luminous arch.
            let _ = write!(
                s,
                "<path d=\"M160 0V200\" stroke=\"{hi}\" stroke-opacity=\".25\" stroke-dasharray=\"4 4\"/>\
<path d=\"M32 164Q160 36 288 164\" fill=\"none\" stroke=\"url(#{id}-sub)\" stroke-width=\"6\" stroke-opacity=\".85\"/>\
<circle cx=\"116\" cy=\"84\" r=\"22\" fill=\"{sec}\" fill-opacity=\".75\"/>\
<circle cx=\"204\" cy=\"84\" r=\"22\" fill=\"{acc}\" fill-opacity=\".75\"/>\
<path d=\"M86 168L116 118L146 168M174 168L204 118L234 168\" fill=\"{sil}\" stroke=\"{hi}\" stroke-opacity=\".5\"/>"
            );
        }
        ArtSubjectKind::SolRing => {
            // Glowing orbital golden solar rings and core flare.
            let _ = write!(
                s,
                "<g transform=\"rotate({angle} {cx} 98)\">\
<circle cx=\"{cx}\" cy=\"98\" r=\"52\" fill=\"none\" stroke=\"{sec}\" stroke-opacity=\".55\" stroke-width=\"4\"/>\
<circle cx=\"{cx}\" cy=\"98\" r=\"38\" fill=\"none\" stroke=\"url(#{id}-sub)\" stroke-width=\"8\"/>\
<ellipse cx=\"{cx}\" cy=\"98\" rx=\"74\" ry=\"20\" fill=\"none\" stroke=\"{hi}\" stroke-opacity=\".78\" stroke-width=\"2.2\"/>\
<circle cx=\"{cx}\" cy=\"98\" r=\"16\" fill=\"{hi}\" fill-opacity=\".9\"/>\
</g>"
            );
        }
        ArtSubjectKind::InstantBurst => {
            // Dynamic diagonal lightning/starlight slash bursting across the frame.
            let _ = write!(
                s,
                "<path d=\"M42 164L138 92L122 110L208 42L192 66L282 26\" fill=\"none\" stroke=\"{acc}\" stroke-width=\"7\" stroke-linecap=\"round\" stroke-opacity=\".45\"/>\
<path d=\"M42 164L138 92L122 110L208 42L192 66L282 26\" fill=\"none\" stroke=\"{hi}\" stroke-width=\"2.6\" stroke-linecap=\"round\"/>\
<circle cx=\"172\" cy=\"82\" r=\"24\" fill=\"{sec}\" fill-opacity=\".42\"/>\
<path d=\"M172 48v68M138 82h68\" stroke=\"{hi}\" stroke-width=\"1.6\" stroke-opacity=\".7\"/>"
            );
        }
        ArtSubjectKind::SorceryRitual => {
            // Concentric arcane sigil circles and inscribed star geometry.
            let _ = write!(
                s,
                "<circle cx=\"{cx}\" cy=\"98\" r=\"58\" fill=\"none\" stroke=\"{acc}\" stroke-width=\"2\" stroke-dasharray=\"8 4\"/>\
<circle cx=\"{cx}\" cy=\"98\" r=\"42\" fill=\"none\" stroke=\"{hi}\" stroke-width=\"1.6\"/>\
<polygon points=\"{cx},44 {},126 {},126\" fill=\"none\" stroke=\"url(#{id}-sub)\" stroke-width=\"2.2\"/>\
<polygon points=\"{cx},152 {},70 {},70\" fill=\"none\" stroke=\"{sec}\" stroke-width=\"1.8\"/>\
<circle cx=\"{cx}\" cy=\"98\" r=\"10\" fill=\"{hi}\"/>",
                cx + 46,
                cx - 46,
                cx + 46,
                cx - 46
            );
        }
        ArtSubjectKind::EquipmentSword => {
            // Forged blade silhouette angled dynamically with gleaming aura.
            let _ = write!(
                s,
                "<g transform=\"rotate({} {cx} 100)\">\
<circle cx=\"{cx}\" cy=\"96\" r=\"48\" fill=\"none\" stroke=\"{sec}\" stroke-opacity=\".4\" stroke-width=\"1.6\"/>\
<path d=\"M{cx} 26L{} 124H{}z\" fill=\"url(#{id}-sub)\" stroke=\"{hi}\" stroke-width=\"1.3\"/>\
<rect x=\"{}\" y=\"122\" width=\"52\" height=\"8\" rx=\"3\" fill=\"{sec}\" stroke=\"{hi}\"/>\
<rect x=\"{}\" y=\"130\" width=\"10\" height=\"30\" rx=\"2\" fill=\"{sil}\" stroke=\"{sec}\"/>\
<circle cx=\"{cx}\" cy=\"164\" r=\"7\" fill=\"{sec}\" stroke=\"{hi}\"/>\
</g>",
                angle + 18,
                cx + 12,
                cx - 12,
                cx - 26,
                cx - 5
            );
        }
        ArtSubjectKind::EnchantmentAura => {
            // Ethereal woven ribbon lattice and floating prisms.
            let _ = write!(
                s,
                "<path d=\"M52 104Q106 32 {cx} 104T268 104\" fill=\"none\" stroke=\"{acc}\" stroke-width=\"4\" stroke-opacity=\".75\"/>\
<path d=\"M52 96Q106 168 {cx} 96T268 96\" fill=\"none\" stroke=\"{sec}\" stroke-width=\"4\" stroke-opacity=\".72\"/>\
<polygon points=\"{cx},56 {},98 {cx},140 {},98\" fill=\"url(#{id}-sub)\" fill-opacity=\".55\" stroke=\"{hi}\" stroke-width=\"1.8\"/>\
<circle cx=\"{cx}\" cy=\"98\" r=\"12\" fill=\"{hi}\" fill-opacity=\".85\"/>",
                cx + 30,
                cx - 30
            );
        }
        ArtSubjectKind::Preservation => {
            // Amber crystalline hex-shield with inner diamond core.
            let _ = write!(
                s,
                "<polygon points=\"{cx},42 {},70 {},126 {cx},154 {},126 {},70\" fill=\"{acc}\" fill-opacity=\".28\" stroke=\"url(#{id}-sub)\" stroke-width=\"4\"/>\
<polygon points=\"{cx},60 {},80 {},116 {cx},136 {},116 {},80\" fill=\"{hi}\" fill-opacity=\".22\" stroke=\"{hi}\" stroke-width=\"1.6\"/>\
<polygon points=\"{cx},76 {},98 {cx},120 {},98\" fill=\"{hi}\" fill-opacity=\".92\"/>",
                cx + 48,
                cx + 48,
                cx - 48,
                cx - 48,
                cx + 32,
                cx + 32,
                cx - 32,
                cx - 32,
                cx + 18,
                cx - 18
            );
        }
        ArtSubjectKind::Destruction => {
            // Crimson shattered plasma core radiating jagged shards.
            let _ = write!(
                s,
                "<circle cx=\"{cx}\" cy=\"98\" r=\"32\" fill=\"url(#{id}-sub)\"/>\
<circle cx=\"{cx}\" cy=\"98\" r=\"18\" fill=\"{hi}\" fill-opacity=\".92\"/>\
<path d=\"M{cx} 28l8 30-16 0zM{} 58l-22 24 12 8zM{} 58l22 24-12 8zM{} 136l22-20-12-10zM{} 136l-22-20 12-10zM{cx} 168l8-30h-16z\" fill=\"{sec}\" stroke=\"{hi}\" stroke-width=\"1\"/>",
                cx + 52,
                cx - 52,
                cx - 50,
                cx + 50
            );
        }
        ArtSubjectKind::Hunt => {
            // Cyan starlight arrow piercing a constellation arc.
            let _ = write!(
                s,
                "<g transform=\"rotate({} {cx} 98)\">\
<path d=\"M74 98h164\" stroke=\"{hi}\" stroke-width=\"3.2\" stroke-linecap=\"round\"/>\
<polygon points=\"{},98 {},76 {},98 {},120\" fill=\"url(#{id}-sub)\" stroke=\"{hi}\" stroke-width=\"1.4\"/>\
<path d=\"M92 78l-16 20 16 20M112 82l-12 16 12 16\" fill=\"none\" stroke=\"{acc}\" stroke-width=\"2.4\"/>\
<path d=\"M124 58q42 40 0 80\" fill=\"none\" stroke=\"{acc}\" stroke-opacity=\".68\" stroke-width=\"2\"/>\
</g>",
                angle - 14,
                cx + 88,
                cx + 50,
                cx + 60,
                cx + 50
            );
        }
        ArtSubjectKind::Erudition => {
            // Golden geometric astrolabe rings and gear teeth.
            let _ = write!(
                s,
                "<circle cx=\"{cx}\" cy=\"98\" r=\"54\" fill=\"none\" stroke=\"{acc}\" stroke-width=\"3\" stroke-dasharray=\"10 6\"/>\
<circle cx=\"{cx}\" cy=\"98\" r=\"38\" fill=\"none\" stroke=\"{hi}\" stroke-width=\"1.8\"/>\
<ellipse cx=\"{cx}\" cy=\"98\" rx=\"58\" ry=\"20\" fill=\"none\" stroke=\"{sec}\" stroke-width=\"2\" transform=\"rotate(28 {cx} 98)\"/>\
<ellipse cx=\"{cx}\" cy=\"98\" rx=\"58\" ry=\"20\" fill=\"none\" stroke=\"{acc}\" stroke-width=\"2\" transform=\"rotate(-28 {cx} 98)\"/>\
<circle cx=\"{cx}\" cy=\"98\" r=\"10\" fill=\"{hi}\"/>"
            );
        }
        ArtSubjectKind::Harmony => {
            // Violet concentric symphony waves & floating note crest.
            let _ = write!(
                s,
                "<circle cx=\"{cx}\" cy=\"98\" r=\"58\" fill=\"none\" stroke=\"{acc}\" stroke-opacity=\".36\" stroke-width=\"2.2\"/>\
<circle cx=\"{cx}\" cy=\"98\" r=\"40\" fill=\"none\" stroke=\"{sec}\" stroke-opacity=\".64\" stroke-width=\"2.4\"/>\
<circle cx=\"{cx}\" cy=\"98\" r=\"22\" fill=\"none\" stroke=\"{hi}\" stroke-width=\"2.6\"/>\
<path d=\"M48 98q28-38 56 0t56 0 56 0 56 0\" fill=\"none\" stroke=\"url(#{id}-sub)\" stroke-width=\"2.6\"/>\
<circle cx=\"{cx}\" cy=\"98\" r=\"8\" fill=\"{hi}\"/>"
            );
        }
        ArtSubjectKind::Nihility => {
            // Obsidian black-hole event horizon and glowing accretion disk.
            let _ = write!(
                s,
                "<g transform=\"rotate({} {cx} 98)\">\
<ellipse cx=\"{cx}\" cy=\"98\" rx=\"92\" ry=\"22\" fill=\"none\" stroke=\"{sec}\" stroke-opacity=\".45\" stroke-width=\"6\"/>\
<ellipse cx=\"{cx}\" cy=\"98\" rx=\"74\" ry=\"16\" fill=\"none\" stroke=\"url(#{id}-sub)\" stroke-width=\"3.2\"/>\
<circle cx=\"{cx}\" cy=\"98\" r=\"32\" fill=\"{acc}\" fill-opacity=\".48\"/>\
<circle cx=\"{cx}\" cy=\"98\" r=\"26\" fill=\"{sil}\" stroke=\"{hi}\" stroke-width=\"1.8\"/>\
</g>",
                angle - 10
            );
        }
        ArtSubjectKind::Abundance => {
            // Jade blossoming lotus boughs and luminous dew pearl.
            let _ = write!(
                s,
                "<path d=\"M{cx} 148Q{} 94 {cx} 44Q{} 94 {cx} 148z\" fill=\"url(#{id}-sub)\" fill-opacity=\".82\"/>\
<path d=\"M{cx} 144Q{} 112 {} 72Q{} 116 {cx} 144z\" fill=\"{acc}\" fill-opacity=\".68\"/>\
<path d=\"M{cx} 144Q{} 112 {} 72Q{} 116 {cx} 144z\" fill=\"{acc}\" fill-opacity=\".68\"/>\
<path d=\"M{cx} 148Q{} 132 {} 108Q{} 140 {cx} 148z\" fill=\"{sec}\" fill-opacity=\".74\"/>\
<path d=\"M{cx} 148Q{} 132 {} 108Q{} 140 {cx} 148z\" fill=\"{sec}\" fill-opacity=\".74\"/>\
<circle cx=\"{cx}\" cy=\"104\" r=\"10\" fill=\"{hi}\"/>",
                cx - 24,
                cx + 24,
                cx - 46,
                cx - 56,
                cx - 20,
                cx + 46,
                cx + 56,
                cx + 20,
                cx - 64,
                cx - 72,
                cx - 32,
                cx + 64,
                cx + 72,
                cx + 32
            );
        }
        ArtSubjectKind::Remembrance => {
            // Frosted crystal prism and orbiting memory shards.
            let _ = write!(
                s,
                "<polygon points=\"{cx},38 {},98 {cx},158 {},98\" fill=\"url(#{id}-sub)\" fill-opacity=\".74\" stroke=\"{hi}\" stroke-width=\"1.8\"/>\
<polygon points=\"{cx},38 {},98 {cx},158\" fill=\"{hi}\" fill-opacity=\".28\"/>\
<polygon points=\"{},66 {},80 {},94 {},80\" fill=\"{sec}\" fill-opacity=\".78\" stroke=\"{hi}\"/>\
<polygon points=\"{},104 {},118 {},132 {},118\" fill=\"{acc}\" fill-opacity=\".78\" stroke=\"{hi}\"/>",
                cx + 34,
                cx - 34,
                cx + 34,
                cx - 58,
                cx - 46,
                cx - 58,
                cx - 70,
                cx + 56,
                cx + 68,
                cx + 56,
                cx + 44
            );
        }
        ArtSubjectKind::Elation => {
            // Dual theatrical starlight masks and celebratory confetti sparks.
            let _ = write!(
                s,
                "<path d=\"M{} 62q22-14 44 0v32q-22 30-44 0z\" fill=\"{acc}\" stroke=\"{hi}\" stroke-width=\"1.6\" transform=\"rotate(-12 {} 86)\"/>\
<path d=\"M{} 68q22-14 44 0v32q-22 30-44 0z\" fill=\"{sec}\" stroke=\"{hi}\" stroke-width=\"1.6\" transform=\"rotate(12 {} 92)\"/>\
<path d=\"M{} 80q8-6 16 0M{} 88q8 8 16 0\" fill=\"none\" stroke=\"{sil}\" stroke-width=\"2\"/>\
<rect x=\"84\" y=\"44\" width=\"8\" height=\"8\" fill=\"{sec}\" transform=\"rotate(24 88 48)\"/>\
<rect x=\"228\" y=\"52\" width=\"9\" height=\"9\" fill=\"{acc}\" transform=\"rotate(-28 232 56)\"/>\
<circle cx=\"160\" cy=\"40\" r=\"5\" fill=\"{hi}\"/>\
<circle cx=\"98\" cy=\"144\" r=\"4\" fill=\"{hi}\"/>\
<circle cx=\"224\" cy=\"140\" r=\"4\" fill=\"{sec}\"/>",
                cx - 52,
                cx - 30,
                cx + 8,
                cx + 30,
                cx + 22,
                cx + 22
            );
        }
    }
}
