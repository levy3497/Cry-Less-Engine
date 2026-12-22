# Werewolf Walk: prova de reprodução

Cena sintética para provar que um projeto toca sozinho do começo ao fim. Ainda não há lobisomem, pelugem nem iluminação final: são dois atores de três triângulos, com o mesmo GLB do projeto [Clips](../clips/README.md), sob a licença MIT do repositório.

Na raiz do repositório:

```sh
cargo run --locked -- game auto --project examples/projects/werewolf-walk
```

A janela abre, o ator esquerdo gira uma vez, o direito repete o movimento e a janela fecha aos 300 ticks (5 s). A câmera segue `state.program.timeline`: sobe para o lado, corta para o ator esquerdo, desliza até o direito e volta ao plano aberto ([ADR 0026](../../../docs/decisoes/0026-timeline-camera.md)). A duração está em `state.program.duration`, em `scene-stage.json`. `--headless` executa a mesma agenda sem janela, sem esperar o relógio. `--backend vulkan|dx12` escolhe o backend.

A saída é uma linha JSON com `step`, `status` e `frames`. Fechar a janela antes do fim retorna o erro `interrupted`.

O modo comandado continua disponível para o mesmo projeto: abra uma sessão como em [Testar Systems](../../../docs/guias/testar-systems.md), com este projeto, a cena `stage` e `game.action` com a ação `wait`. Esta cena não tem física, então `game.step` não se aplica.
