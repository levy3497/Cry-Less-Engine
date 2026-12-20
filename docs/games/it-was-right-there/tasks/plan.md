# Escopo de integração do jogo de referência

O jogo é um caso de validação do núcleo. Os [controles e regras](../DESIGN.md) e os [testes reproduzíveis](../VALIDACAO.md) são as referências atuais. O [checklist](todo.md) registra as etapas implementadas.

- O runtime compartilha a transição de jogo entre teclado, replay e sessão comandada.
- A cena incorpora a geometria de referência sem depender de importador de assets.
- A edição usa a revisão da cena. Comandos de jogo verificam a rodada e o passo esperados.
- O replay verifica as regras sem abrir uma janela. Os testes gráficos verificam apresentação e captura separadamente.

Mudanças nesses contratos devem atualizar o roteiro e os testes correspondentes.
