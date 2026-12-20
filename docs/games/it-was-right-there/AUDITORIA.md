# Critérios de revisão do jogo de referência

O jogo exercita um conjunto limitado de contratos. Consulte o [design](DESIGN.md) para as regras e a [validação](VALIDACAO.md) para os casos reproduzíveis.

| Área | O que proteger |
| --- | --- |
| Entrada e simulação | A sequência por passo deve produzir o mesmo estado; foco e reinício não devem acumular entrada. |
| Colisão e vitória | O personagem não atravessa a barreira, e a vitória exige contenção completa na meta. |
| Sessão | Comandos desatualizados não devem modificar a rodada. Capturar ou consultar não deve avançar a partida comandada. |
| Apresentação | A posição consultada deve corresponder à posição desenhada. |
| Replay | O roteiro deve poder verificar a simulação sem janela. |

A partida não demonstra física geral, ferramenta de autoria ou suporte a outros gêneros.
