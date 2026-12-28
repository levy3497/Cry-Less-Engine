#[test]
fn comeca_com_tres_moedas() {
    play(crate::game, |p| {
        p.step(2);
        assert_eq!(count(p, "coin"), 3);
        assert!(reads(p, "Moedas: 0/3"));
        assert!(!reads(p, "Vitória"));
    });
}

#[test]
fn chegar_perto_pega() {
    play(crate::game, |p| {
        walk_to(p, [4.0, 0.0]);
        p.step(2);
        assert_eq!(count(p, "coin"), 2);
        assert!(reads(p, "Moedas: 1/3"));
    });
}

#[test]
fn de_longe_nao_pega() {
    play(crate::game, |p| {
        walk_to(p, [2.0, 0.0]);
        p.step(2);
        assert_eq!(count(p, "coin"), 3);
    });
}

#[test]
fn as_tres_acabam_o_jogo() {
    play(crate::game, |p| {
        walk_to(p, [4.0, 0.0]);
        walk_to(p, [-4.0, 3.0]);
        p.until("aparecer Vitória", 900, |p| {
            steer(p, [0.0, -5.0]);
            reads(p, "Vitória")
        });
        assert!(reads(p, "Moedas: 3/3"));
        p.step(2);
        let end = at(p, "player");
        p.hold(&["w"]);
        p.step(60);
        assert_eq!(at(p, "player"), end);
    });
}
