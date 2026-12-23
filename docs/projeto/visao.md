# Projeto

A Cry Less Engine busca ser uma engine generalista, predominantemente em Rust, que desenvolvedores e agentes de IA possam usar para criar e modificar projetos, executar jogos, inspecionar comportamento e repetir testes.

A ideia é manter o runtime reutilizável. O jogo é conteúdo, não uma cópia modificada do motor. O código se concentra em capacidades que projetos diferentes compartilham; informações de autoria e de simulação têm contratos explícitos que agentes conseguem consumir com economia de contexto.

## Princípios

- **Operabilidade:** CLI, interfaces estruturadas, diagnóstico e observação por texto; imagens para avaliação visual.
- **Eficiência mensurável:** medir RAM, VRAM, CPU, GPU e volume de mensagens antes de classificar um ganho.
- **Generalidade:** sistemas compõem por dados, com limites e regressões claras.
- **Manutenção pública:** decisões fundamentadas, testes reproduzíveis, integração por PR e licença [MIT](../../LICENSE).

## Escopo da fase atual

Consolidar Windows e Linux e os sistemas básicos de cena, física, materiais, animação, áudio e gameplay declarativo. Evoluir o formato compacto e as interfaces existentes sem criar trabalho redundante. O [roadmap](roadmap.md) distingue capacidade integrada, limites e próximos marcos.

Demonstrações complexas, novas plataformas e um editor tradicional não são prioridades deste ciclo. A maturidade será julgada por contratos confiáveis e projetos independentes, não pela quantidade de funcionalidades anunciadas.

## Participação

Mantenedores definem prioridades e promovem marcos; contribuidores e agentes implementam e verificam mudanças delimitadas. O [fluxo de contribuição](../../CONTRIBUTING.md) descreve a integração. Para entender o código, consulte [arquitetura](arquitetura.md); para experimentar, comece pelo [guia de instalação](../guias/instalacao.md).
