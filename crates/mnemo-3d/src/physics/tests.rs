use super::*;
use crate::maker::samples;

fn sim(text: &str) -> Sim {
    let m = Model::parse(text).expect(text);
    assert!(m.problems.is_empty(), "{:?}", m.problems);
    Sim::new(&m)
}

/// A part's place in real metres.
fn at(s: &Sim, name: &str) -> Vec3 {
    let i = s.model().part(name).expect(name);
    s.pose(i).w_axis.truncate() * s.model().metres
}

/// Seconds for one whole swing, from the moments `f` crosses `middle` going up.
fn period(s: &mut Sim, middle: f32, f: impl Fn(&Sim) -> f32) -> f32 {
    let (mut crossings, mut last) = (Vec::new(), f(s));
    while crossings.len() < 6 && s.time() < 60.0 {
        s.step(STEP);
        let now = f(s);
        if last < middle && now >= middle {
            crossings.push(s.time() - STEP * (now - middle) / (now - last));
        }
        last = now;
    }
    assert!(crossings.len() == 6, "it does not swing");
    (crossings[5] - crossings[0]) / 5.0
}

#[test]
fn pendulum_period_is_two_pi_root_l_over_g() {
    let mut s = sim(samples::PENDULUM);
    for (length, gravity) in [
        (1.0, 9.81),
        (0.4, 9.81),
        (1.8, 9.81),
        (1.0, 1.62),
        (1.0, 24.8),
    ] {
        s.set("length", length);
        s.set("gravity", gravity);
        s.reset();
        let t = period(&mut s, 0.0, |s| at(s, "Weight").x);
        let want = std::f32::consts::TAU * (length / gravity).sqrt();
        println!("L {length} g {gravity}: {t:.4} s, theory {want:.4} s");
        assert!(
            (t / want - 1.0).abs() < 0.03,
            "L {length} g {gravity}: {t} against {want}"
        );
    }
    assert_eq!(s.faults, 0);
}

#[test]
fn pendulum_keeps_its_energy_and_its_length() {
    let mut s = sim(samples::PENDULUM);
    let top = |s: &mut Sim| {
        let mut m = 0.0f32;
        for _ in 0..240 * 3 {
            s.step(STEP);
            m = m.max(at(s, "Weight").x);
            let reach = at(s, "Weight").distance(at(s, "Pivot"));
            assert!(
                (reach - 1.0).abs() < 0.005,
                "the rod changed length: {reach}"
            );
        }
        m
    };
    let first = top(&mut s);
    for _ in 0..60 * 30 {
        s.step(1.0 / 60.0);
    }
    let later = top(&mut s);
    assert!(
        (later / first - 1.0).abs() < 0.05,
        "swing went from {first} to {later}"
    );
}

#[test]
fn spring_period_is_two_pi_root_m_over_k() {
    let mut s = sim(crate::maker::EXAMPLE);
    for (k, m) in [(30.0, 0.5), (60.0, 1.0)] {
        s.set("stiffness", k);
        s.set("load", m);
        s.reset();
        let rest = 0.95 - m * 9.81 / k;
        let t = period(&mut s, rest, |s| at(s, "Weight").y);
        let want = std::f32::consts::TAU * (m / k).sqrt();
        println!("k {k} m {m}: {t:.4} s, theory {want:.4} s");
        assert!((t / want - 1.0).abs() < 0.03, "{t} against {want}");
    }
}

#[test]
fn falling_takes_the_right_time_on_the_moon_too() {
    for (g, want) in [
        ("earth", (2.0f32 * 5.0 / 9.81).sqrt()),
        ("moon", (2.0f32 * 5.0 / 1.62).sqrt()),
    ] {
        let mut s = sim(&format!(
            "gravity: {g}\nground: 0\npart Ball | ball 0.5 | at 0 5.5 0 | moving 2kg | bounce 0.5"
        ));
        while at(&s, "Ball").y > 0.52 && s.time() < 10.0 {
            s.step(STEP);
        }
        assert!(
            (s.time() / want - 1.0).abs() < 0.03,
            "{g}: {} against {want}",
            s.time()
        );
        // It bounces, but not as high as it started, and comes to rest on the ground.
        let mut high = 0.0f32;
        for _ in 0..240 * 30 {
            s.step(STEP);
            high = high.max(at(&s, "Ball").y);
        }
        assert!(high > 1.0 && high < 3.5, "{g}: bounced to {high}");
        assert!((at(&s, "Ball").y - 0.5).abs() < 0.05);
    }
}

#[test]
fn spider_walks_on_its_feet() {
    let mut s = sim(samples::SPIDER);
    let legs = s
        .model()
        .spec
        .parts
        .iter()
        .filter(|p| p.name == "Foot")
        .count();
    assert_eq!(legs, 8);
    let start = at(&s, "Body");
    let (mut low, mut high, mut tilt) = (f32::MAX, 0.0f32, 1.0f32);
    for i in 0..60 * 12 {
        s.step(1.0 / 60.0);
        if i > 60 {
            let y = at(&s, "Body").y;
            low = low.min(y);
            high = high.max(y);
            let b = s.model().part("Body").unwrap();
            tilt = tilt.min(s.pose(b).y_axis.y);
        }
    }
    let gone = at(&s, "Body") - start;
    println!("walked {gone} m in 12 s, body between {low} and {high}, lean {tilt}");
    assert!(gone.z.abs() > 0.3, "it only went {gone}");
    assert!(
        gone.x.abs() < gone.z.abs() * 0.25,
        "it does not walk straight: {gone}"
    );
    assert!(
        low > 0.05 && high < 0.16 && tilt > 0.95,
        "it does not stand up"
    );
    assert_eq!(s.faults, 0);
    // Its feet do the work: without gravity to press them down, it goes nowhere much.
    let mut m = s.model().clone();
    m.gravity = 0.0;
    m.ground = None;
    let mut s = Sim::new(&m);
    for _ in 0..60 * 12 {
        s.step(1.0 / 60.0);
    }
    assert!((at(&s, "Body") - start).z.abs() < 0.05);
}

#[test]
fn drone_hovers_climbs_sinks_and_leans() {
    let mut s = sim(samples::DRONE);
    let body = s.model().part("Body").unwrap();
    assert!((s.mass(body).unwrap() - 1.0).abs() < 1e-3);
    let start = at(&s, "Body");
    let run = |s: &mut Sim, secs: usize| {
        for _ in 0..60 * secs {
            s.step(1.0 / 60.0);
        }
    };
    run(&mut s, 5);
    let drift = at(&s, "Body") - start;
    println!("hover drift {drift}");
    assert!(drift.length() < 0.05, "it does not hover: {drift}");
    s.set("tilt", 15.0);
    run(&mut s, 3);
    let lean = s
        .pose(body)
        .y_axis
        .truncate()
        .angle_between(Vec3::Y)
        .to_degrees();
    let gone = at(&s, "Body") - start;
    println!("lean {lean}, went {gone}");
    assert!((lean - 15.0).abs() < 3.0);
    assert!(gone.z > 1.0, "leaning forward moves it forward: {gone}");
    assert!(gone.y.abs() < 0.3);
    s.set("tilt", 0.0);
    s.set("throttle", 60.0);
    let y = at(&s, "Body").y;
    run(&mut s, 3);
    assert!(at(&s, "Body").y > y + 0.5, "more throttle climbs");
    s.set("throttle", 20.0);
    run(&mut s, 12);
    let end = at(&s, "Body");
    assert!(
        end.y < 0.2 && end.y > 0.05,
        "too little throttle lands it: {end}"
    );
    assert_eq!(s.faults, 0);
}

#[test]
fn poses_start_where_the_model_is_drawn() {
    for (name, text) in samples::ALL {
        let s = sim(text);
        let scene = s.model().scene();
        for (i, p) in scene.parts.iter().enumerate() {
            let d = s
                .pose(i)
                .w_axis
                .truncate()
                .distance(p.rest.w_axis.truncate());
            assert!(d < SCENE_RADIUS * 0.4, "{name}: {} is {d} away", p.name);
            if matches!(name, "cell") {
                assert!(d < 1e-3);
            }
        }
    }
}

#[test]
fn a_run_is_the_same_whatever_the_frame_rate_and_after_reset() {
    let mut a = sim(samples::SPIDER);
    let mut b = sim(samples::SPIDER);
    for _ in 0..240 {
        a.step(1.0 / 120.0);
    }
    for _ in 0..60 {
        b.step(1.0 / 30.0);
    }
    let near = |a: &Sim, b: &Sim| at(a, "Body").distance(at(b, "Body")) < 2e-3;
    assert!(near(&a, &b));
    let first = b.poses().to_vec();
    b.reset();
    assert_eq!(b.time(), 0.0);
    for _ in 0..60 {
        b.step(1.0 / 30.0);
    }
    assert!(first[0].abs_diff_eq(b.pose(0), 0.05));
    // A stalled frame moves a moment, not a minute.
    let t = b.time();
    b.step(60.0);
    assert!(b.time() - t <= MAX_FRAME + STEP);
    b.step(f32::NAN);
}

#[test]
fn hostile_models_stay_finite() {
    for text in [
        // Everything inside everything else.
        "part a | box 1 1 1 | moving | repeat 20 by 0.01 0 0\nground: 0",
        "part a | box 1 1 1 | moving 0.0001kg\npart b | box 1 1 1 | of a | hinge z | motor 99999rpm | mass 9999\nground: 0",
        "part a | ball 1 | hinge x | swing 179deg at 20hz\npart b | ball 1 | at 0 2 0 | of a | hinge y | swing 170deg at 20hz\npart c | box 5 1 1 | at 3 0 0 | of b | hinge z | motor -5000rpm",
        "part a | ball 1\npart b | ball 0.1 | at 0 -3 0 | of a | spring 9999999 damping 999999 | mass 0.001",
        "part a | box 1 1 1 | slide y | spring 9999999 | mass 0.001 | push 1e8 1e8 1e8 | velocity 1e8 0 0",
        "gravity: 300\nunits: nm\nground: 0\npart a | box 1 1 1 | at 0 5 0 | moving | lift 9999999 | steady 60 0 60",
        "part a | box 1 1 1 | moving | velocity 0 1e6 0\nground: 0",
        "part a | box 1 0.0001 1 | moving\npart b | tube 0.0001 0 0 0, 5 0 0 | moving | at 0 1 0\nground: 0",
    ] {
        let Ok(m) = Model::parse(text) else { continue };
        let mut s = Sim::new(&m);
        for i in 0..60 * 5 {
            s.step(1.0 / 60.0);
            s.push(0, Vec3::splat(if i == 30 { 1e12 } else { 0.0 }));
            assert!(s.poses().iter().all(|p| p.is_finite()), "{text}");
        }
        println!("{} faults: {}", s.faults, text.lines().next().unwrap());
    }
}

#[test]
fn joined_parts_and_links_stay_joined() {
    let mut s = sim("units: m\npart Top | box 1 0.1 0.1 | at 0 3 0\n\
        part Upper | rod 0.05 1 | at 0 2.5 0 | pivot 0 3 0 | hinge z | start 100deg | mass 1\n\
        part Lower | rod 0.05 1 | at 0 -1 0 | of Upper | pivot 0 -0.5 0 | hinge z | start 40deg | mass 1\n\
        part Bob | ball 0.1 | at 0 -0.6 0 | of Lower | mass 0.5\n\
        part Chain | ball 0.1 | at 0.5 2.6 0 | of Top | ball | pivot 0.4 0 0 | mass 0.2\n\
        part String | link Top Bob | rod 0.01");
    let i = |s: &Sim, n: &str| s.model().part(n).unwrap();
    for _ in 0..60 * 20 {
        s.step(1.0 / 60.0);
        let m = s.model().metres;
        let on = |n: &str, p: Vec3| s.pose(i(&s, n)).transform_point3(p / m) * m;
        let gap = on("Upper", Vec3::Y * -0.5).distance(on("Lower", Vec3::Y * 0.5));
        assert!(gap < 0.02, "the elbow came apart: {gap}");
        assert!(on("Upper", Vec3::Y * 0.5).distance(Vec3::new(0.0, 3.0, 0.0)) < 0.02);
        let string = s.pose(i(&s, "String"));
        let end = string.transform_point3(
            Vec3::Y * 0.5 * {
                let p = &s.model().spec.parts;
                Vec3::from(p[i(&s, "Bob")].position).distance(Vec3::from(p[i(&s, "Top")].position))
            },
        );
        assert!(end.distance(s.pose(i(&s, "Bob")).w_axis.truncate()) < 0.1);
    }
    assert_eq!(s.faults, 0);
}

#[test]
fn spinning_carries_children_round() {
    let mut s = sim("gravity: none\npart Sun | ball 2 | glow\n\
        part Earth | ball 0.5 | at 8 0 0 | pivot 0 0 0 | spin y 15rpm\n\
        part Moon | ball 0.2 | at 1.2 0 0 | of Earth | pivot 0 0 0 | spin y 60rpm");
    let start = at(&s, "Earth");
    for _ in 0..60 {
        s.step(1.0 / 60.0);
    }
    // A quarter turn, anticlockwise from above.
    assert!(
        at(&s, "Earth").distance(Vec3::new(0.0, 0.0, -8.0)) < 0.2,
        "{}",
        at(&s, "Earth")
    );
    assert!((at(&s, "Earth").distance(at(&s, "Moon")) - 1.2).abs() < 1e-2);
    s.reset();
    assert!(at(&s, "Earth").distance(start) < 1e-3);
}
