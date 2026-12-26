# Roadmap

A prioridade é uma engine generalista em que uma IA consiga fazer um jogo inteiro e conferi-lo por texto. O desenvolvimento contínuo acontece em `next`; `main` recebe séries quando o mantenedor decide que um marco está pronto. Não há calendário de lançamento.

O que já existe está no [README](../../README.md), e os limites de cada parte, no [ADR 0063](../decisoes/0063-rewrite-for-agents.md).

## Próximos passos

1. **Um jogo pequeno e original,** feito por uma IA só com a ferramenta: tela inicial, inimigos, dano, som, salvar e fim. Serve para mostrar o que falta.
   **Aceite:** os casos de teste jogam do título ao fim, por texto.
2. **Mundo grande:** terreno carregado aos poucos, chão dos inimigos feito só onde eles andam, sombras de longe e modelos com menos detalhe à distância.
   **Aceite:** o `describe` conta o que foi desenhado e refeito, e a repetição continua idêntica.
3. **Muita gente na tela:** animação na placa de vídeo e objetos iguais desenhados juntos.
   **Aceite:** a imagem é a mesma de antes, com menos chamadas de desenho. Plano: [placa de vídeo](plano-gpu.md).
4. **Conforme os jogos pedirem:** controle, luzes por região da tela, partículas, desvio entre inimigos e jogo em rede.

Mudanças amplas começam numa [issue](https://github.com/levy3497/Cry-Less-Engine/issues). As [decisões](../decisoes/README.md) registram os critérios.
