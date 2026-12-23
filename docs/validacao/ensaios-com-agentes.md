# Ensaios de regressão conduzidos por agentes

O objetivo é medir se as interfaces da CLE ajudam um agente a encontrar, reproduzir e corrigir uma regressão a partir de um sintoma. Os ensaios iniciais da T6 foram feitos sobre um protótipo que já saiu do runtime. Consulte o [registro histórico](../historico/t6-apresentacao.md#t6-05-e-t6-07--ensaio-experimental-para-agentes); os comandos e resultados daquela revisão não são instruções para a engine atual.

## Preparação

Use fixtures pequenas existentes ou um caso sintético independente. Selecione três revisões: uma base que passa, uma cópia descartável que falha pelo sintoma e uma correção de referência que passa. O agente recebe apenas a revisão defeituosa e um relato mínimo. O avaliador mantém o teste reservado separado da área gravável do autor.

## Procedimento

1. Fixar revisão, orçamento de tempo e chamadas, permissões e ambiente antes do ensaio.
2. Pedir a menor reprodução que o agente consegue verificar, com o primeiro estado divergente ou intervalo de ticks.
3. Usar os contratos atuais: estado, eventos com cursor, observação seletiva e erros estruturados. Quando a propriedade for aparência, acrescentar captura e critério visual.
4. Reaplicar teste e patch em cópias limpas. Exigir falha na versão defeituosa, sucesso na corrigida e regressões preservadas.
5. Comparar cenários equivalentes com sessões novas. Não inferir melhoria geral a partir de uma única rodada.

## Aceite e evidência

Registre revisão, comandos, sequência de entrada, condição de sucesso, controle negativo, resultado e riscos. Compare chamadas, execuções, intervenção humana e tempo de maneira privada. A evidência publicada deve ser sanitizada; não incluir métricas de computadores pessoais nem expor o caso reservado.

Se a engine já fornece informação suficiente por texto, não exigir imagem. Só adicionar uma nova operação de observação quando um caso concreto demonstrar a lacuna. Consulte os [critérios técnicos](criterios-de-medicao.md) e as [ferramentas para agentes](../projeto/ferramentas-para-agentes.md).
