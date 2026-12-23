# Três chaves

Duas fases. Na primeira, pegue as três chaves amarelas e atravesse o portão até a saída. Na segunda, fuja dos dois guardas vermelhos e chegue à saída.

```
cargo run --locked -- game play --project examples/projects/keys
```

Clique na janela. WASD anda. Se um guarda pegar você, R tenta de novo.

O percurso vencedor está no teste `keys_is_won_and_lost_across_both_levels` em `tests/session.rs`.
