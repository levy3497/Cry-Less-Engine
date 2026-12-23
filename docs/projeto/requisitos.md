# Requisitos

Os requisitos abaixo são objetivos permanentes. O [roadmap](roadmap.md) indica a cobertura atual; a implementação e seus limites constam das referências e ADRs.

## Funcionais

| ID | Requisito |
| --- | --- |
| FR-01 | Agentes devem conseguir criar e configurar um projeto por operações estruturadas. |
| FR-02 | Agentes devem conseguir criar e modificar cenas, entidades e componentes. |
| FR-03 | Agentes devem conseguir importar e consultar assets com metadados úteis. |
| FR-04 | Agentes devem conseguir configurar materiais, shaders, câmeras e iluminação. |
| FR-05 | Deve ser possível executar jogos e coletar logs, erros e métricas legíveis por máquina. |
| FR-06 | Ferramentas de validação devem permitir testes automatizados e execução headless quando aplicável. |
| FR-07 | O sistema deve permitir capturas para inspeção de aparência, além de observação textual para comportamento. |
| FR-08 | O runtime deve poder ser distribuído sem carregar ferramentas de desenvolvimento desnecessárias. |

## Não funcionais

| ID | Requisito |
| --- | --- |
| NFR-01 | Windows e Linux são plataformas-alvo. |
| NFR-02 | Uso de RAM e VRAM deve ser observado por subsistema e otimizado com base em medições. |
| NFR-03 | Interfaces entre módulos devem ser explícitas e documentadas. |
| NFR-04 | A camada de ferramentas para agentes deve ser independente de um único fornecedor de modelos. |
| NFR-05 | Validações públicas devem ser reproduzíveis e não incluir dados de computadores pessoais. |
| NFR-06 | A arquitetura deve permitir substituir dependências sem acoplar o projeto inteiro a uma implementação. |

## Critérios transversais

- Erros devem indicar contexto, causa provável e ação possível; uma falha não deve resultar apenas em mensagem genérica.
- Mudanças que alterem contratos devem atualizar documentação e ADR quando necessário.
- Desempenho só pode ser anunciado com dados reproduzíveis.
- Requisitos quantitativos de memória, latência ou autonomia permanecem pendentes até existir protótipo e método de medição.
