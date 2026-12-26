fn over(p: &mut Play) {
    p.until("aparecer Fim de jogo", 1500, |p| reads(p, "Fim de jogo"));
    p.step(2);
}

#[test]
fn o_inimigo_da_a_volta_na_parede() {
    play(crate::game, |p| {
        p.step(2);
        assert!(reads(p, "Vida: 3"));
        p.until("o inimigo alcançar o jogador", 900, |p| {
            let [x, _, z] = at(p, "enemy");
            let inside = x.abs() < 3.0 && (z - 4.0).abs() < 0.25;
            assert!(!inside, "o inimigo entrou na parede, em x = {x}, z = {z}");
            reads(p, "Vida: 2")
        });
    });
}

#[test]
fn perde_uma_vida_por_segundo() {
    play(crate::game, |p| {
        p.until("perder a primeira vida", 900, |p| reads(p, "Vida: 2"));
        p.step(50);
        assert!(reads(p, "Vida: 2"), "perdeu outra antes de 1 s");
        p.until("perder a segunda vida", 30, |p| reads(p, "Vida: 1"));
    });
}

#[test]
fn o_fim_para_os_dois() {
    play(crate::game, |p| {
        over(p);
        let end = [at(p, "player"), at(p, "enemy")];
        p.hold(&["s"]);
        p.step(60);
        assert_eq!([at(p, "player"), at(p, "enemy")], end);
    });
}

#[test]
fn r_recomeca() {
    play(crate::game, |p| {
        walk_to(p, [-3.0, -3.0]);
        over(p);
        p.press("r");
        p.step(3);
        assert!(reads(p, "Vida: 3") && !reads(p, "Fim de jogo"));
        let ([x, _, z], [ex, _, ez]) = (at(p, "player"), at(p, "enemy"));
        assert!(x.hypot(z) < 0.3, "o jogador está em {x}, {z}");
        assert!(ex.hypot(ez - 8.0) < 0.5, "o inimigo está em {ex}, {ez}");
        p.until("perder vida de novo", 900, |p| reads(p, "Vida: 2"));
    });
}

#[test]
fn a_parede_barra_o_jogador() {
    play(crate::game, |p| {
        p.hold(&["w"]);
        // Sem parede estaria em z = 4, e o inimigo ainda longe demais para barrá-lo.
        p.step(80);
        let z = at(p, "player")[2];
        assert!(z > 2.5 && z < 3.75, "parou em z = {z}");
    });
}
