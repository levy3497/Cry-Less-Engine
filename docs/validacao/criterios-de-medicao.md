# Validação técnica

A documentação pública descreve procedimentos reproduzíveis, critérios de aceitação e limites de cobertura. Não publica medições de computadores pessoais nem apresenta resultados isolados como capacidade da engine.

## Verificação contínua

O [workflow de CI](../../.github/workflows/ci.yml) compila e testa a engine em Windows e Linux. As verificações gráficas em Linux exercitam Wayland e X11 com renderização por software. Isso verifica o fluxo de execução, não desempenho em hardware.

## Comparar mudanças

1. Defina o comportamento a preservar, a revisão e o caso de teste.
2. Compare entradas equivalentes; separe simulação, desenho e captura.
3. Prefira uma regressão automatizada ou um caso funcional pequeno.
4. Vincule resultados de CI revisados. Mantenha perfis, logs brutos, identificadores e dados de dispositivos fora do repositório.

O [tutorial de analytics](../guias/analytics.md) reuniu os comandos de coleta, a interpretação dos percentis e a comparação em condições equivalentes. Veja também os [comandos de desenvolvimento](../guias/desenvolvimento.md) e os [critérios do jogo de referência](../games/it-was-right-there/VALIDACAO.md).
