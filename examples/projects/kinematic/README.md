# Kinematic

Fixture sintética de colisores por entidade: cápsula, piso, parede fina, sensor e entidade apenas visual. Todos os objetos usam a mesma malha procedural; os colliders sao dados independentes. `physics.speed_m_s`, formas, offsets, filtros e enabled podem mudar no projeto sem recompilar o binario.

Abra o projeto pelos contratos normais, descubra project.capabilities e inicie a cena room com control=commanded. Headless nao exige display. Use game.step com direcao D; a cápsula para antes da parede. Consulte game.events para physics/physics_move e reset para restaurar o estado inicial. O projeto nao inclui assets externos, programa declarativo ou audio.

`python -B tools/verify-physics.py target/debug/cryless` verifica o binario copiado fora do checkout, os tres papeis, retencao e lotes de 1/2/60 ticks. Acrescente vulkan para captura, movimento e igualdade de pixels apos reset; use .exe no Windows. Os [limites e coordenadas](../../../docs/decisoes/0017-entity-colliders.md) descrevem o controlador cinemático; o exemplo Crates cobre a primeira fatia de dinâmica rígida.
