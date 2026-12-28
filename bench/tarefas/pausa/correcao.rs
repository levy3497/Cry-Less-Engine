/// Onde estão o jogador e a bola, antes e depois de um segundo segurando `w`.
fn second(p: &mut Play) -> [[[f32; 3]; 2]; 2] {
    let before = [at(p, "player"), at(p, "ball")];
    p.hold(&["w"]);
    p.step(60);
    p.hold(&[]);
    [before, [at(p, "player"), at(p, "ball")]]
}

fn still(p: &mut Play) {
    let [before, after] = second(p);
    assert_eq!(before, after, "algo andou");
}

fn moving(p: &mut Play) {
    let [[player, ball], [player_now, ball_now]] = second(p);
    assert!(player_now[2] - player[2] > 2.0, "o jogador não andou");
    assert_ne!(ball, ball_now, "a bola não andou");
}

fn paused(p: &mut Play) {
    p.click("Jogar");
    p.step(20);
    p.press("escape");
    p.step(5);
    assert!(p.shows("Continuar") && p.shows("Sair"));
}

#[test]
fn nada_anda_no_titulo() {
    play(crate::game, |p| {
        p.step(5);
        assert!(p.shows("Jogar") && reads(p, "Ilha"));
        still(p);
    });
}

#[test]
fn jogar_comeca() {
    play(crate::game, |p| {
        p.click("Jogar");
        p.step(5);
        assert!(!p.shows("Jogar") && !reads(p, "Ilha"));
        moving(p);
    });
}

#[test]
fn a_bola_vai_e_volta() {
    play(crate::game, |p| {
        p.click("Jogar");
        let (mut low, mut high) = (0.0f32, 0.0f32);
        for _ in 0..600 {
            p.step(1);
            let x = at(p, "ball")[0];
            (low, high) = (low.min(x), high.max(x));
        }
        assert!(
            (low + 3.0).abs() < 0.2 && (high - 3.0).abs() < 0.2,
            "foi de {low} a {high}"
        );
    });
}

#[test]
fn a_pausa_para_tudo() {
    play(crate::game, |p| {
        paused(p);
        still(p);
    });
}

#[test]
fn continuar_segue() {
    play(crate::game, |p| {
        paused(p);
        p.click("Continuar");
        p.step(5);
        assert!(!p.shows("Continuar"));
        moving(p);
    });
}

#[test]
fn escape_tambem_fecha_a_pausa() {
    play(crate::game, |p| {
        paused(p);
        p.press("escape");
        p.step(5);
        assert!(!p.shows("Continuar"));
        moving(p);
    });
}

#[test]
fn sair_fecha_o_jogo() {
    play(crate::game, |p| {
        paused(p);
        assert_eq!(p.query()["quit"], false);
        p.click("Sair");
        assert_eq!(p.query()["quit"], true);
    });
}
