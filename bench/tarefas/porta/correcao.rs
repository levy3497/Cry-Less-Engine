fn take_key(p: &mut Play) {
    walk_to(p, [5.0, 0.0]);
    p.press("e");
    p.step(2);
    assert_eq!(count(p, "key"), 0, "a chave devia ter saído do mundo");
}

/// Anda para a frente por 5 segundos e diz até onde foi.
fn push(p: &mut Play) -> f32 {
    p.hold(&["w"]);
    p.step(300);
    p.hold(&[]);
    at(p, "player")[2]
}

#[test]
fn porta_fechada_barra() {
    play(crate::game, |p| {
        let z = push(p);
        assert!(z > 3.0 && z < 5.0, "parou em z = {z}");
    });
}

#[test]
fn sem_chave_fica_trancada() {
    play(crate::game, |p| {
        walk_to(p, [0.0, 3.6]);
        assert!(!reads(p, "Trancada"));
        p.press("e");
        p.step(2);
        assert!(reads(p, "Trancada"));
        p.step(60);
        let z = push(p);
        assert!(z < 5.0, "passou sem chave, até z = {z}");
    });
}

#[test]
fn com_chave_abre() {
    play(crate::game, |p| {
        take_key(p);
        walk_to(p, [0.0, 3.6]);
        p.press("e");
        p.step(60);
        let z = push(p);
        assert!(z > 7.0, "parou em z = {z}");
    });
}

#[test]
fn de_longe_nao_abre() {
    play(crate::game, |p| {
        take_key(p);
        walk_to(p, [0.0, 1.0]);
        p.press("e");
        p.step(60);
        let z = push(p);
        assert!(z < 5.0, "abriu de longe: foi até z = {z}");
    });
}

#[test]
fn de_longe_nao_pega_a_chave() {
    play(crate::game, |p| {
        p.press("e");
        p.step(2);
        assert_eq!(count(p, "key"), 1);
    });
}

#[test]
fn a_parede_continua_depois_de_abrir() {
    play(crate::game, |p| {
        take_key(p);
        walk_to(p, [0.0, 3.6]);
        p.press("e");
        p.step(60);
        walk_to(p, [5.0, 3.6]);
        let z = push(p);
        assert!(z < 5.0, "atravessou a parede, até z = {z}");
    });
}
