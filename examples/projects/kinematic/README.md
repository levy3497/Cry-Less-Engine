# Kinematic

Fixture sintetica de colisores por entidade: capsule, piso, parede fina, sensor e entidade apenas visual. Todos os objetos usam a mesma malha procedural; os colliders sao dados independentes. `physics.speed_m_s`, formas, offsets, filtros e enabled podem mudar no projeto sem recompilar o binario.

Abra o projeto pelos contratos normais, descubra project.capabilities e inicie a cena room com control=commanded. Headless nao exige display. Use game.step com direcao D; a capsule para antes da parede. Consulte game.events para physics/physics_move e reset para restaurar o estado inicial. O projeto nao inclui assets externos, programa declarativo ou audio.

`python -B tools/verify-physics.py target/debug/cryless` verifica o binario copiado fora do checkout, os tres papeis, retencao e lotes1/2/60. Acrescente vulkan para captura, movimento e igualdade de pixels apos reset; use .exe no Windows. Os [limites e coordenadas](../../../docs/decisoes/0017-entity-colliders.md) distinguem o controlador cinematico de dinamica rigida.
