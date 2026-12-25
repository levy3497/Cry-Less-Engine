# 0013 — Fronteiras de importação e sessão

> **Estado da implementação:** Integrada. Os limites de combustível e saída originais foram ampliados para PNG no [0025](0025-base-color-texture.md). A fronteira WASM continua válida.

Proposta original de 20/12/2026.

O proprietário do processo escolhe o diretório confiável de trabalho, o diretório de capturas e o papel. O protocolo não recebe esses caminhos nem escolhe permissões. Clientes não confiáveis devem receber somente o canal da sessão restrita. Um usuário com shell e acesso ao executável pode iniciar outra sessão com as próprias permissões. O avaliador deve manter o oráculo fora da pasta gravável pelo autor.

## Decodificação

A sessão entrega uma cópia em memória do asset autorizado por ID. O processo auxiliar recebe esses bytes por stdin, sem variáveis de ambiente herdadas. Ele executa somente o módulo WebAssembly compilado com a engine. A engine não carrega módulos fornecidos pelo projeto. O módulo não importa funções, inclusive WASI, e não recebe caminho, acesso à rede, credenciais ou handles. A aplicação nativa que hospeda o interpretador continua com a identidade do operador. O isolamento de capacidades vale para o módulo e não substitui o isolamento do sistema operacional se houver falha no interpretador.

O limite de entrada é 16 MiB, a memória linear tem teto de 96 MiB, o orçamento do interpretador é de 200 milhões de unidades de execução e a resposta tem teto de 4 MiB. O supervisor encerra o processo após 8 segundos. Uma falha recusa a operação com diagnóstico genérico. A primeira prova processa o cabeçalho e o comprimento de imagens PPM P6 produzidas pela engine. A saída é metadado, sem pixels.

O interpretador wasmi 2.0.6 (MIT ou Apache-2.0) permite medir execução e limitar memória em Windows e Linux. A alternativa de executar o parser nativo em um filho simples conserva a autoridade do processo. A alternativa de sandbox nativa exigiria implementações específicas por sistema. O custo escolhido é iniciar um processo e interpretar o módulo a cada inspeção. Avaliar a latência antes de adotar lotes. A interface de substituição usa bytes de entrada e saída. A compilação exige o alvo wasm32-unknown-unknown, mas a distribuição incorpora o módulo. O build interno usa o mesmo lockfile, modo offline e diretório de destino próprio.

## Concorrência

O leitor verifica identidade e número de links conforme a decisão 0012, obtém um bloqueio de leitura compartilhado e compara o conteúdo em duas passagens pelo mesmo arquivo. Também compara tamanho e data de modificação. O catálogo usa a cópia validada mesmo após a remoção do original. Bloqueios Unix são cooperativos. A verificação detecta mudanças observadas entre leituras, sem garantir atomicidade de toda a árvore de arquivos.

Na captura, a publicação exige arquivo temporário exclusivo, bloqueio, identidade estável e um único link antes da publicação sem sobrescrita. O diretório de destino deve ser exclusivo do operador. Verificações por nome e publicação são operações distintas. Não oferecer escrita concorrente nesse diretório a terceiros. O salvamento de cenas usa a raiz aberta, exige revisão atual, revalida os dados do projeto antes da publicação e preserva o último arquivo íntegro por meio de versões sem sobrescrita.

## Verificação

Os testes security_ exercitam isolamento, concorrência e autorização. A matriz de CI executa os testes Rust e MCP nos dois sistemas. Casos de regressão devem recusar a operação sem divulgar caminhos, sem mudar a revisão e sem derrubar a sessão.

### Modelos estáticos

A implementação do GLB mantém a leitura de chunks, buffer views e accessors dentro do módulo isolado. O host valida novamente a malha e os índices, compõe a hierarquia e só então instala a cena. O interpretador usa portable-dispatch para não depender da otimização de chamadas de cauda na pilha nativa. O host usa glam 0.34.3 com licença MIT ou Apache-2.0 para matrizes, decomposição e quaternions, sem backend gráfico próprio. A alternativa de compor Euler por soma falharia com rotação e escala de pais. A dependência fica na conversão do modelo. O teste de aceitação deve comparar limites mundiais, instâncias compartilhadas e cores sob dois backends.
