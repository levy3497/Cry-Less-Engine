# 0019 — Materiais locais resolvidos antes dos passes

> **Estado da implementação:** Integrada. A compatibilidade com nomes de materiais dos jogos foi removida pelo [0032](0032-remove-named-materials.md); defaults ficaram neutros no [0033](0033-neutral-defaults.md).

Decisão de 2026-12-21. Complementa os ADRs 0014 e 0015.

## Decisao e precedencia

O teste grafico reproduziu N04: um material explicito perdeu precedencia para janelas Facade. Resolver uma tabela de materiais por execucao e um indice por instancia antes dos passes elimina retornos legados que ignoravam cor e flags. Assignment explicito tem prioridade sobre preset, inclusive Goal/destaque. Sem assignment, efeitos legados permanecem. Cor, depth e sombra de piso consultam a mesma classificacao cast/receive; unlit e escolha explicita de dados.

Finish preserva rgb/checker/cast/receive e acrescenta unlit e ate4 camadas ordenadas. Checker antigo equivale a uma camada UV de escala8 e fator0.6 e conta nesse limite. Tipos limitados: checker, band, rect, side, edges e grid, com escalas/cores/mascaras validadas. UV e padrao local; world_xz/world_vertical sao coordenadas globais escolhidas explicitamente no material, nao regras por nome de objeto. Nao ha codigo de shader do projeto, PBR ou importador novo.

O projeto Street agora declara seus padroes e assignments nos dados. A compatibilidade de presets asphalt/sidewalk/facade e uma conversao explicita em runtime/materials.rs para as mesmas definicoes; o shader generico nao guarda coordenadas ou nomes de rua. Cores legadas passam por RGB8, com arredondamento subpixel de cor. Eureka (MIT, e23fa025ae6c639c44566521cd99f2231a9e9744, render_extract_system) e Blade (MIT,1c7ed041cb24b707ed84fb986df366e36425989c, parse_shaders) foram referencias de separacao/teste, sem codigo ou backend incorporado.

A alternativa de acrescentar condicionais ao shader de rua manteria divergências entre os passes. Uma tabela de materiais com operações limitadas fornece o mesmo contrato aos passes e evita carregar código do projeto na GPU. O compromisso é um novo layout de GPU e a necessidade de um binário mais recente para cenas com camadas.

## Limites e layout

Maximo4096 definicoes e4 camadas por material, com cotas numericas em runtime/materials.rs. O budget cobra estimativa2048bytes por definicao; nao e RSS/VRAM. A tabela GPU e imutavel durante o run, compartilhada entre instancias, com416bytes por definicao e verificacao do limite do device antes de alocar. Assignments podem mudar por acao sem reenviar todas as definicoes.

O objeto GPU permanece48bytes e o stride de instancia permanece count+1. O padding antigo de finish transporta um indice com marcador float normal, evitando FTZ; color e flags ficam na tabela. Depth e color recebem o mesmo buffer. Nenhum GPU culling, indirect draw, nova biblioteca matematica ou RenderSnapshot de copia integral foi introduzido.

## Provas, compatibilidade e limites

Prova offscreen Vulkan: assignment explicito sobre Facade/Goal e demais presets; UV invariante apos transladar objeto/camera; coordenadas mundiais explicitamente variam; cast afeta sombras e concorda entre depth/fallback; receive altera pixels sombreados de uma malha receptora. A falha de precedencia foi observada antes da correcao. A prova Street roda no binário real em duas cópias portáteis, compara todos os pixels da migração em Vulkan e valida caminhada sem janela nas duas versões. A unidade de render usa cenas sintéticas para testar endereçamento de 2050 slots e pelo.

Campos novos sao opcionais e binarios antigos os rejeitam explicitamente. Projetos antigos continuam aceitos pela conversao; Street atualizado precisa deste binario. Clipes, audio por recurso e perfis de escala sao recortes posteriores. A cobertura local de Vulkan nao implica paridade de todas GPUs ou producao geral.
