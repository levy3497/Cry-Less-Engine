# Design de It Was Right There

Você controla um cubo que precisa levar a entrega até uma área verde do outro lado do pátio. Uma barreira bloqueia a linha reta e deixa uma passagem pela direita. A partida acaba quando toda a base do cubo cabe na área de entrega. Uma tecla reinicia imediatamente.

## Regras

- **Movimento** com WASD ou setas. W avança em −Z, S recua em +Z, D vai para +X e A para −X. Teclas opostas se anulam em cada eixo. Se sobrarem direções nos dois eixos, X tem prioridade. Esse padrão de entrada usa um eixo por passo e mantém a velocidade constante.
- **Colisão** com caixas alinhadas aos eixos. O jogador encosta no obstáculo e pode andar ao longo dele. A aproximação limita a posição ao primeiro contato. Contato exato é permitido. Penetração é proibida.
- **Vitória** quando a base inteira fica na meta, incluindo suas bordas. A posição congela após a vitória. R restaura o início em uma nova rodada, limpa teclas pressionadas e reinicia o contador de passos.
- **Câmera** fixa, oblíqua, com a barreira, a passagem e a meta visíveis. A meta recebe cor verde e deve ter um contorno ou marca visível. Vitória precisa de um sinal visível e de um estado consultável.

## Geometria

Uma unidade de mundo é a unidade da engine. O cubo padrão tem lado 2, então cada componente de escala corresponde à metade da dimensão visual. A colisão de jogo usa XZ e compartilha os limites do mapa com a representação visual.

| Elemento | Dimensões |
| --- | --- |
| Piso | Y = −1. O pátio jogável vai de −5 a 5 em X e Z. O centro do jogador fica entre −4,5 e 4,5 |
| Jogador | Lado 1. Centro inicial [0, −0,5, 3] |
| Barreira | X de −5 a 2 e Z de −0,5 a 0,5. Centro [−1,5, −0,5, 0], escala [3,5, 0,5, 0,5] |
| Passagem | Lado +X da barreira. Para cruzar sem penetrar, o centro do jogador tem X ≥ 2,5 |
| Meta | X de −1 a 1 e Z de −4 a −2. Marcador baixo com topo ligeiramente acima do piso. Atua como sensor |
| Centro para vitória | X de −0,5 a 0,5 e Z de −3,5 a −2,5 |
| Câmera | Posição [0, 13, 9], alvo [0, −1, 0], FOV vertical 50° |

Planta esquemática, com X positivo à direita e Z negativo para cima.

```text
-5 X                             +5 X
 +-----------------------------------+
 |             [ META ]              |  -Z
 |               <---------+        |
 |                         ^         |
 |######################## |         |  barreira
 |            bloqueio     |         |
 |               +---------+         |
 |               ^                   |
 |             [ INÍCIO ]            |  +Z
 +-----------------------------------+
```

A borda do pátio deve ficar legível. O renderizador de hoje desenha um piso que continua além da área jogável. Marcas da borda podem ser acrescentadas como decoração sem alterar as caixas de colisão.

## Simulação e sessão

- Usar 60 passos por segundo e deslocamento cardinal de 1/16 por passo. Representar as posições da partida em múltiplos inteiros de 1/16 e converter para f32 na apresentação. Isso permite igualdade exata para o mapa de referência.
- No modo com teclado, um acumulador converte tempo em passos. Adotar teto inicial de 8 passos por atualização. Em atraso maior, descartar passos inteiros excedentes e preservar apenas a fração para a próxima atualização. Ao perder foco, pausar e limpar entradas e acumulador. Ao voltar, aguardar nova entrada.
- No modo comandado, passos chegam em lotes explícitos. A mesma simulação alimenta a execução sem janela e a rota MCP. Renderizar, consultar ou capturar não avança a partida comandada.
- Tratar identidade da sessão, ID da execução, revisão da cena, ID da rodada e passo atual como conceitos distintos. Uma mutação de partida verifica rodada e passo esperado. Um reset começa outra rodada e volta ao passo 0.
- Em execução comandada, a janela é observadora da partida. O teclado controla a partida local. Separar a origem de entrada evita que um frame de janela ou uma tecla modifique o roteiro do agente.

## Limite da primeira versão

Uma cena, um jogador, um objetivo e um reinício. Adiar gravidade, salto, inventário, cronômetro, áudio, importação de assets, persistência, materiais completos e física geral. A representação inicial usa cubos e um marcador simples. A execução visível e a automação compartilham as regras e podem ter capturas diferentes entre plataformas.
