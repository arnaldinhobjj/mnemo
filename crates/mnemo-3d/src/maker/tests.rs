use super::*;

fn ok(text: &str) -> Model {
    Model::parse(text).expect(text)
}

#[test]
fn samples_and_the_example_read_without_a_problem() {
    for (name, text) in samples::ALL.into_iter().chain([("example", EXAMPLE)]) {
        let m = ok(text);
        assert!(m.problems.is_empty(), "{name}: {:?}", m.problems);
        assert!(
            text.lines().count() < 80,
            "{name} is too long to be a model reply"
        );
        assert_eq!(m.moves.len(), m.spec.parts.len());
        assert!(
            m.spec.parts.iter().all(|p| !p.description.is_empty()),
            "{name}"
        );
        let r = m.scene().bounds().radius();
        assert!((r - SCENE_RADIUS).abs() < 0.5, "{name} radius {r}");
        println!(
            "{name}: {} parts, {} triangles",
            m.spec.parts.len(),
            m.scene().triangle_count()
        );
    }
}

#[test]
fn guide_holds_the_example() {
    let g = prompt_guide();
    assert!(g.contains(EXAMPLE.trim()) && !g.contains("{EXAMPLE}"));
}

#[test]
fn every_shape_and_word_in_the_guide_is_known() {
    let m = ok("title: All\n\
        part a | box 1 2 1\npart b | ball 1 | at 3 0 0\npart c | ellipsoid 1 2 1 | at 6 0 0\n\
        part d | cylinder 1 2 | at 9 0 0\npart e | cone 1 0.5 2 | at 12 0 0\n\
        part f | capsule 0.5 2 | at 15 0 0\npart g | ring 1 0.2 | at 18 0 0\n\
        part h | tube 0.2 0 0 0, 1 1 0, 2 0 0 | at 21 0 0\npart i | shell 1 0.1 | cut | at 24 0 0\n\
        part j | dome 1 0.1 | at 27 0 0\npart k | coil 1 2 5 0.1 | at 30 0 0\n\
        part l | gear 20 1 0.3 | at 33 0 0\npart m | wheel 1 0.3 | at 36 0 0\n\
        part n | lathe 0 0, 1 0, 0.5 2, 0 2 | at 39 0 0\npart o | prism 0.3 0 0, 1 0, 0 1 | at 42 0 0");
    assert!(m.problems.is_empty(), "{:?}", m.problems);
    assert_eq!(m.spec.parts.len(), 15);
    for p in &m.scene().parts {
        assert!(
            p.mesh.is_valid() && p.mesh.triangle_count() > 0,
            "{}",
            p.name
        );
    }
}

#[test]
fn numbers_take_units_sums_and_sliders() {
    let v: Values = [("length".to_string(), 1.5)].into();
    let one = |s: &str| {
        words(s)
            .iter()
            .filter_map(|w| sum(w, &v))
            .map(|x| x.0)
            .collect::<Vec<_>>()
    };
    assert_eq!(one("0 -1 2"), [0.0, -1.0, 2.0]);
    assert_eq!(one("0 3 - length 0"), [0.0, 1.5, 0.0]);
    assert_eq!(one("(3 - length)*2 1"), [3.0, 1.0]);
    assert_eq!(one("[1, 2, 3]"), [1.0, 2.0, 3.0]);
    assert_eq!(one("(1, 2, 3)"), [1.0, 2.0, 3.0]);
    assert_eq!(one("20deg 2 kg 1e-2 -length"), [20.0, 2.0, 0.01, -1.5]);
    assert_eq!(sum("120deg/s", &v), Some((120.0, Some("deg/s".into()))));
    assert_eq!(sum("1/0", &v), None);
    assert_eq!(sum("nonsense", &v), None);
}

#[test]
fn copies_go_where_they_are_asked_to() {
    let m = ok(
        "part Hub | ball 1\npart Leg | box 1 1 1 | at 4 0 0 | of Hub | repeat 4 around y\n\
                part Toe | ball 0.3 | at 1 0 0 | of Leg\npart Ear | ball 0.5 | at 1 3 0 | mirror x",
    );
    assert_eq!(m.spec.parts.len(), 1 + 4 + 4 + 2);
    let at = |id: &str| m.scene().parts[m.part(id).unwrap()].rest.w_axis.truncate() / m.k;
    assert!(at("leg_1").distance(Vec3::new(4.0, 0.0, 0.0)) < 1e-3);
    assert!(
        at("leg_2").distance(Vec3::new(0.0, 0.0, -4.0)) < 1e-3,
        "{}",
        at("leg_2")
    );
    // Children sit in the frame of their own copy.
    assert!(
        at("toe_2").distance(Vec3::new(0.0, 0.0, -5.0)) < 1e-3,
        "{}",
        at("toe_2")
    );
    assert!(at("ear_2").distance(Vec3::new(-1.0, 3.0, 0.0)) < 1e-3);
    assert_eq!(m.moves[m.part("toe_3").unwrap()].parent, m.part("leg_3"));
}

#[test]
fn a_mirrored_part_is_a_true_mirror_image() {
    let m = ok(
        "part Wing | tube 0.1 0 0 0, 1 2 0.5, 2 2.5 3 | at 1 1 1 | turn 20 30 40 | mirror x\n\
                part Tip | prism 0.2 0 0, 1 0, 0 2 | at 2 0 1 | turn 0 50 10 | of Wing",
    );
    let s = m.scene();
    for name in ["wing", "tip"] {
        let get = |n: usize| {
            let p = &s.parts[m.part(&format!("{name}_{n}")).unwrap()];
            p.bounds.transformed(p.rest);
            p.mesh
                .positions
                .iter()
                .map(|q| p.rest.transform_point3(Vec3::from(*q)))
                .fold((Vec3::MAX, Vec3::MIN), |(a, b), q| (a.min(q), b.max(q)))
        };
        let ((a0, a1), (b0, b1)) = (get(1), get(2));
        let want = (Vec3::new(-a1.x, a0.y, a0.z), Vec3::new(-a0.x, a1.y, a1.z));
        assert!(
            b0.distance(want.0) < 0.2 && b1.distance(want.1) < 0.2,
            "{name}: {b0} {b1} {want:?}"
        );
    }
}

#[test]
fn json_reads_as_the_same_model() {
    let m = ok(
        r##"{"title":"Swing","units":"m","sliders":[{"name":"len","min":0.5,"max":2,"value":1,"unit":"m","label":"Length"}],
        "parts":[{"name":"Bar","shape":{"type":"cylinder","radius":0.05,"height":2},"at":[0,2,0],"turn":[0,0,90],"color":"#ff0000","fixed":true},
                 {"name":"Seat","shape":"box 0.4 0.05 0.3","at":[0,"2-len",0],"pivot":[0,2,0],"hinge":"z","start":"20deg","mass":5,"note":"Sit | here",
                  "more":[{"shape":"ball 0.05","at":[0.2,0.1,0]}]}]}"##,
    );
    assert!(m.problems.is_empty(), "{:?}", m.problems);
    assert_eq!(m.spec.parts.len(), 2);
    assert_eq!(m.sliders[0].name, "len");
    assert_eq!(m.spec.parts[0].color, [1.0, 0.0, 0.0]);
    assert_eq!(m.spec.parts[1].shapes.len(), 2);
    let j = m.moves[1].joint.as_ref().unwrap();
    assert!((j.start - 20f32.to_radians()).abs() < 1e-5);
    let half = m.scene().parts[0].bounds.max.y;
    assert!(
        (half / m.k - 1.0).abs() < 0.01,
        "radius and height were swapped"
    );
}

#[test]
fn nonsense_is_skipped_and_never_panics() {
    for bad in [
        "",
        "{",
        "{}",
        "[]",
        "```model\n```",
        "part",
        "part |",
        "| | |",
        "+ ball 1",
        "part a | ball",
        "part a | ball NaN",
        "part a | ball -1",
        "part a | box 0 0 0",
        "part a | of a",
        "slider",
        "part a | tube 1",
        "part a | link a a",
    ] {
        assert!(Model::parse(bad).is_err(), "{bad:?}");
    }
    let m = ok(
        "hello there\n- part A | ball 1 | wibble 3 | of Nobody | repeat x\n\
        + box\n+ box 1 1 1 | at 1e30 0 0\npart A | ball 2 | of B\npart B | ball 1 | of A\n\
        part C | ball 1 | repeat 100000 by 1 0 0 | hinge q | motor | swing | limit | spring\n\
        slider x 1 1\nslider y 5 1 900 | \npart D | gear 9999 1 | at ((((1 | steady | push | lift",
    );
    assert!(m.problems.len() >= 6, "{:?}", m.problems);
    assert!(m.spec.parts.len() <= MAX_PARTS);
    // Every way of cutting a good block short, and of losing a character, still reads.
    for text in [EXAMPLE, samples::PENDULUM] {
        for i in (0..text.len())
            .step_by(7)
            .filter(|&i| text.is_char_boundary(i))
        {
            let _ = Model::parse(&text[..i]);
            let mut t = text.to_string();
            t.remove(i);
            let _ = Model::parse(&t);
        }
    }
    let _ = Model::parse(&format!(
        "part a | ball {}1{}",
        "(".repeat(5000),
        ")".repeat(5000)
    ));
    let _ = Model::parse(&"part é | ball 1 | note: ü\n".repeat(5000));
}

#[test]
fn too_much_is_capped() {
    let mut t = String::new();
    for i in 0..390 {
        t.push_str(&format!(
            "part p{i} | ball 1 | at {i} 0 0 | repeat 50 around y\n"
        ));
    }
    let m = ok(&t);
    assert!((200..=MAX_PARTS).contains(&m.spec.parts.len()));
    assert!(m.scene().triangle_count() <= MAX_TRIANGLES);
}

#[test]
fn sliders_change_the_model() {
    let m = ok(samples::PENDULUM);
    let y = |m: &Model| m.spec.parts[m.part("Weight").unwrap()].position[1] / m.k;
    let long = m.with("length", 1.5).unwrap();
    assert!((y(&m) - 1.2).abs() < 1e-3 && (y(&long) - 0.7).abs() < 1e-3);
    assert_eq!(m.with("length", 99.0).unwrap().sliders[0].value, 1.8);
    assert!(m.with("nothing", 1.0).is_none());
}

#[test]
fn still_models_stay_still() {
    assert!(!ok(samples::CELL).can_run());
    assert!(ok(samples::CELL).is_cut());
    assert!(!ok("part Bridge | box 9 1 2\npart Pier | box 1 4 2 | at 0 -2 0").can_run());
}
