# Experimento de janela e desenho com winit e wgpu

> Registro histórico do ciclo indicado. Os comandos e limites refletem aquela revisão; consulte o [roadmap atual](../../../projeto/roadmap.md) para o estado da engine.

Protótipo independente usado para avaliar a escolha registrada no [ADR 0002](../../../decisoes/0002-mvp-platform.md). Não faz parte do executável principal. Os resultados do protótipo não definem os requisitos da engine.

## Executar

Com Rust, linker e sessão gráfica configurados, execute nesta pasta:

```
cargo build --locked
cargo run --locked -- vk
```

O programa desenha uma cena fixa, registra o resultado em JSON e produz um PPM. Execute em uma pasta de trabalho descartável. O argumento `bad-shader` após o backend provoca a falha de shader usada para conferir o diagnóstico. A saída pode conter detalhes do ambiente; não publique o JSON bruto.

Para verificar a engine, siga o [guia de desenvolvimento](../../../guias/desenvolvimento.md).
