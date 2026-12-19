# Entrega no Pátio

Primeiro jogo de validação proposto para a Cry Less Engine. Uma partida curta comprova movimento, colisão, vitória e reinício com o mesmo resultado em execução local e automatizada.

| Arquivo | Conteúdo |
| --- | --- |
| [Design](DESIGN.md) | Regras, controles e mapa em planta |
| [Plano de execução](tasks/plan.md) | Entregas da T5-09 à T5-17, dependências e pontos de controle |
| [Checklist](tasks/todo.md) | Critérios e evidências por tarefa |
| [Auditoria](AUDITORIA.md) | Lacunas na engine, riscos e verificações prioritárias |
| [Validação](VALIDACAO.md) | Roteiro de referência, casos de teste e matriz de ambiente |
| [Cena de referência](cena-de-referencia.json) | Geometria e câmera que o esquema atual da engine aceita |
| [Roteiro de referência](roteiro-de-referencia.json) | Entradas e resultados esperados para futuros testes de partida |

## Estado

Planejamento da primeira partida de validação. A cena de referência serve para inspeção de geometria. Movimento, colisão, marcador verde, vitória e reinício dependem de implementação na engine.

A referência técnica é a Cry Less Engine após o controle da T5-07 e T5-08. Os IDs da T5 seguem o plano dessa engine. Esta pasta registra os detalhes específicos do jogo.

O GPT‑6.3 Astra analisou o desenho, as dependências e os riscos técnicos. A auditoria é de leitura do código e dos contratos, complementada pela verificação do roteiro e da cena.
