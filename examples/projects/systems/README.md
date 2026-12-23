# Systems

Projeto sintético composto, com recursos originais incluídos no próprio projeto. A capsule e controlada pela fisica; sensor_enter produz o sinal retido entered; interact exige esse sinal, muda um material, teleporta uma entidade apenas visual e emite um cue logico. Duração de 120 ticks comprova que o mesmo relogio avanca por game.step e game.action.

Inicie room com control=commanded. Envie game.step D por 60 ticks, depois interact por 1 tick e neutral por 59 ticks. Consulte capacidades, estado e game.events sem ler src. Antes de entrar no sensor, interact falha sem mutacao. Reset restaura o inicio. A ação finish também pode terminar a rodada após a entrada no sensor.

O verificador `tools/verify-physics.py` copia o mesmo binario para fora do checkout, executa kinematic e systems, testa os tres papeis e compara o historico com lotes1/2/60. Com vulkan, valida movimento/material por pixels e reset. O [ADR0018](../../../docs/decisoes/0018-composed-simulation.md) define ordem, posse de Transform, condicoes e sinais retidos.

O mesmo projeto carrega o rig sintético de Clips para o ator e recursos WAV para `click` e `finish`. O verificador `tools/verify-systems.py` prova salvar e reabrir em outra pasta, trocar o clip e deslocar o obstáculo por dados, reconciliar uma resposta perdida e preservar o estado autoral durante a execução. A opção `vulkan` acrescenta capturas no começo, depois da interação e depois de reset.
