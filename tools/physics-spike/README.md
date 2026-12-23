# Estudo isolado de colisao

> Estudo isolado concluído. Rapier já está incorporado ao runtime, com colisores, corpos dinâmicos e controle de ator. Para o contrato vigente, veja [ADR 0017](../../docs/decisoes/0017-entity-colliders.md), [0039](../../docs/decisoes/0039-dynamic-bodies.md) e [0050](../../docs/decisoes/0050-actor-movement.md). O conteúdo abaixo registra a comparação original; não é uma proposta para reimplementá-la.

Estas crates sao estudos de teste, fora do workspace e do binario da CLE. Nao alteram cena, schema, protocolo, parser WASM, biblioteca matematica ou dependencias do runtime. Compile separadamente; o estudo Rapier usa Parry transitivamente e fixa a mesma revisao para comparar as mesmas queries, sem instalar dois backends no runtime.

```sh
cargo +stable test --locked --manifest-path tools/physics-spike/parry/Cargo.toml
cargo +stable test --locked --manifest-path tools/physics-spike/rapier/Cargo.toml
```

Os dois estudos rodam nos jobs foundation existentes, com alvo de compilacao compartilhado entre estudos e timeout de cinco minutos. Nao criam um sexto check. Nao executam viewer, janela, GPU ou audio.

## Referencias e decisao

| Referencia | Revisao | Licenca e uso |
| --- | --- | --- |
| dimforge/parry | b3c3584ce9be9bf6edb821fd7548b817087131ff | Apache-2.0; queries/shape_cast e teste issue_106, dependencia apenas do estudo |
| dimforge/rapier | 475caa3ff4646fd9a796b67d14116256f4962bc7 | Apache-2.0; control/character_controller, examples3d/sensor3, pipeline/physics_world; controlador do estudo |
| avianphysics/avian | 85e38751db4028363d02c683a8905da41f4edbaf | MIT OR Apache-2.0 confirmado em crates/avian3d/Cargo.toml; schedule/time e collision_events como referencia de ordem; nenhuma dependencia Bevy |

Parry satisfaz as queries geometricas do recorte, incluindo capsule, sphere e box. Nao oferece sozinho o controlador de personagem nem agenda de eventos. Rapier fornece deslizamento, rampa e correcao de penetracao estacionaria no controlador existente. Isso evita escrever um solver para realizar a prova. A escolha de dependencia de producao continua aberta: ausencia de rigid bodies como requisito favorece avaliar um adaptador pequeno de queries, mas nao justifica prometer um controlador completo do Parry. Avian nao e candidato de dependencia desta entrega. Jolt nao foi comparado porque nenhum requisito deste estudo exige FFI.

As crates fixam features explicitas, `enhanced-determinism`, commits e lockfiles. Isso nao promete identidade binaria entre plataformas. Rapier declara MSRV 1.86; o MSRV efetivo inclui as dependencias do lockfile e deve ser conferido antes de fixar uma toolchain minima. Os candidatos usam glamx/glam de versao diferente da CLE: uma integracao futura precisa conversores de arrays, sem trocar a biblioteca matematica do motor. Memoria de corpo, RSS e custo de build nao sao equivalentes; resultados de maquina pessoal permanecem privados.

O metadata dos lockfiles resolve 48 dependencias no estudo Parry e 63 no Rapier (excluindo a crate de estudo), sem `links` nativos declarados. A maior versao minima declarada pelas dependencias e Rust 1.90; compilar em stable nao valida esse minimo. As expressoes de licenca declaradas sao permissivas, incluindo Unicode-3.0 em dependencia transitiva. Isso nao substitui revisao de avisos ao distribuir. O estudo mede processo de teste e build incremental separadamente em evidencia privada; ainda nao ha comparacao de build frio ou memoria do runtime integrado.

## Provas e limites

A fixture e sintetica: piso, parede de 1 cm, rampa, caixa estatica, capsule de raio 0.35 m e meia-altura de segmento 0.6 m, sensor e duas formas diferentes associadas a uma malha visual compartilhada. Queries recebem geometria e pose; camera/material/mesh nao sao entradas de colisao. A comparacao com `src/terrain.rs` importa diretamente o controlador atual e converte explicitamente 60000 unidades por metro. O ponto antigo para em 0.999 m antes da parede em x=1 m; a capsule para em 0.65 m. Essa diferenca e intencional e impede alegar equivalencia.

Parry executa sete testes; Rapier executa os mesmos sete e mais seis. Cobrem TOI, witness e normal em coordenadas documentadas, penetracao/tangencia, velocidade alta, piso, rampa/borda, deslizamento, sensor sem bloqueio, sensor start/stop, disable, handle removido, rejeicao antes de mutacao, limite do adaptador, reset e 60 ticks com lotes 1/2/60. Contatos do controlador sao ordenados por ID dentro de cada tick. A fila de sensores de Rapier neste estudo e consumida uma vez: nao e o futuro historico com cursor da CLE.

Tolerancias: queries f32 ate 0.0002 m; pose do controlador ate 0.002 m, tick fixo de 1/60 s e offset de contato 0.001 m. Inputs finitos e velocidade ate 600 m/s; lote 1..60. Essas cotas sao do adaptador de estudo, nao ampliam limites publicos da CLE. A fixture usa ate 32 colliders no adaptador e rejeita duplicacao de ID antes de inserir. Inicialmente penetrante com movimento e penetracoes profundas ainda precisam criterio de recuperacao; o teste estacionario nao prova todos os casos.

Ainda nao comprovados pelo estudo: editor/protocolo, acao+fisica no mesmo tick, identidade entre geracoes de um mundo reconstruido, transform local/escala nao uniforme, filtros configurados por projeto, sensores atravessados inteiramente num tick, custo real de memoria, replay do runtime integrado e rigid bodies. Sem essas provas, nao promover o adaptador a contrato publico nem declarar fisica completa. O reset aqui reconstroi a fixture; handles de um mundo nunca podem ser aceitos no seguinte sem geracao de execucao.

## Contrato a provar antes da integracao

O projeto associa collider ao ID publico da entidade, independentemente da malha. Mundo em metros, Y para cima, quaternion normalizado e offset local explicito. Escala nao uniforme deve ter conversao validada por forma ou rejeicao; nenhum collider implicito para entidade visual. Tipos iniciais static/kinematic/sensor, box/sphere/capsule; massa/dinamica fora deste recorte. O limite e validado antes da criacao de corpos. O mapa de entidade para handle inclui a geracao do mundo; handle interno nao vira indice publico.

Ordem: validar acao e progresso -> intencoes -> controlador/fisica -> poses e contatos ordenados -> regras/sinais -> eventos consultaveis -> extracao visual/audio. Somente a fase fisica escreve a pose do corpo controlado; `move_to` permanece teleporte explicito e precisa politica de conflito se aplicado no mesmo tick. Signal declarativo e contact fisico tem payloads distintos. Uma integracao futura exige ADR e testes de compatibilidade dos projetos existentes antes de mudar essa ordem.
