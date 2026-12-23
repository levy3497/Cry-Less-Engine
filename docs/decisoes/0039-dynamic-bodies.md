# 0039 — Corpos dinâmicos

> **Estado da implementação:** Primeira fatia integrada. A gravidade e o pulo opcionais do ator são tratados no [0050](0050-actor-movement.md).

Estado original: Proposta, 2026-12-22. Primeira fatia implementada.

## Contexto

`physics` aceita um só ator cinemático e o resto é estático ou sensor. Empurrar uma caixa pede corpos dinâmicos.

## Spike

O estudo inicial usou quatro caixas, um piso e um ator que empurra, em uma sequência fixa de ticks com Rapier. As provas versionadas de Crates e de física são a referência reproduzível atual.

- Mesmo resultado, bit a bit, em dois processos, em lotes de 1 e 60 ticks e em build debug e release.
- Inserir os corpos em outra ordem muda o resultado.
- Caixa que sai do piso cai sem parar.

Não coberto: Linux, outra arquitetura, pilhas altas, repetição depois de reset.

## Decisão proposta

Primeira fatia: corpos dinâmicos empurrados pelo ator atual. Vários atores controlados ficam para outra fatia.

- `kind: "dynamic"` em `physics.colliders`, com `mass_kg` opcional de 0,1 a 1000.
- No máximo 16 corpos dinâmicos, dentro dos 32 colisores.
- Gravidade fixa de 9,81 m/s² só nos dinâmicos. O ator segue cinemático, como hoje.
- Corpos entram no mundo em ordem de ID da entidade, nunca na ordem do arquivo.
- Ordem do tick: mover o ator, aplicar impulsos do contato, um passo do Rapier, sensores, histórico, apresentação.
- Corpo cuja origem passa de ±1000 m é desligado no tick, fica onde estava e publica `world_boundary`.
- Reset recria o mundo a partir da cena, para não herdar caches do solver.
- `move_to` continua proibido em entidade com colisor.

## Replay

O relatório ganha `bodies`, com posição e rotação por entidade, só quando houver corpo dinâmico. Projetos sem `dynamic` não mudam. A repetição vale para o mesmo binário e a mesma plataforma; entre plataformas só depois de verificada no CI.

## Aceite

- Empurrar uma caixa e repetir em outro processo dá o mesmo relatório.
- Trocar a ordem dos colisores no arquivo não muda o resultado.
- Reset e repetir dá o mesmo resultado.
- Recusas: 17 corpos dinâmicos, forma inválida, massa fora do limite, penetração inicial.
- Corpo que sai do mundo é desligado e registrado.

## Alternativas

Empurrar caixas com regras próprias, sem o solver, evita a dependência de determinismo, mas não faz queda nem pilha. Passar o ator para corpo dinâmico muda o controle que já funciona.

## Como ficou

- Massa padrão de 10 kg. O ator empurra com 80 kg fixos.
- Corpos não dormem e usam detecção contínua.
- Corpo dinâmico precisa estar habilitado e não pode começar dentro de outro sólido.
- Sensores continuam reagindo só ao ator.
- `bodies` traz `entity`, `position_m`, `rotation_degrees` e `active`, em ordem de ID.
- Com corpos dinâmicos, o mundo não faz a passada só de colisão depois do passo: no Rapier fixado ela consome mudanças sem avisar o solver.

Exemplo: [crates](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/examples/projects/crates/README.md). `tools/verify-physics.py` repete o empurrão entre processos, com lotes e ordem de colisores diferentes.
