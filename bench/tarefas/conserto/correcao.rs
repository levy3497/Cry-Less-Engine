#[test]
fn as_regras_continuam() {
    play(crate::game, |p| {
        p.step(2);
        assert!(reads(p, "Pontos: 0") && reads(p, "Lâmpada: apagada"));
        assert_eq!(count(p, "crystal"), 3);
        walk_to(p, [3.0, 0.0]);
        p.press("e");
        p.step(2);
        assert!(reads(p, "Pontos: 10") && reads(p, "Lâmpada: acesa"));
        assert_eq!(count(p, "crystal"), 2);
    });
}

#[test]
fn carregar_devolve_pontos_e_cristais() {
    play(crate::game, |p| {
        walk_to(p, [3.0, 0.0]);
        p.step(2);
        let (save, place) = (p.save(), at(p, "player"));
        walk_to(p, [0.0, 4.0]);
        p.step(2);
        assert!(reads(p, "Pontos: 20"));
        p.load(&save);
        p.step(2);
        assert!(reads(p, "Pontos: 10"), "os pontos não voltaram");
        assert_eq!(count(p, "crystal"), 2);
        assert_eq!(at(p, "player"), place);
    });
}

#[test]
fn carregar_devolve_a_lampada() {
    play(crate::game, |p| {
        p.press("e");
        let save = p.save();
        p.press("e");
        p.step(2);
        assert!(reads(p, "Lâmpada: apagada"));
        p.load(&save);
        p.step(2);
        assert!(reads(p, "Lâmpada: acesa"), "a lâmpada não voltou");
    });
}

#[test]
fn as_teclas_salvam_e_carregam() {
    play(crate::game, |p| {
        walk_to(p, [3.0, 0.0]);
        p.step(2);
        p.press("k");
        p.step(2);
        walk_to(p, [0.0, 4.0]);
        p.press("l");
        p.step(4);
        assert!(reads(p, "Pontos: 10"));
        assert_eq!(count(p, "crystal"), 2);
    });
}
