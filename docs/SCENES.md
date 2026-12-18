# Cenas por JSON — esquema 1

`cryless scene --stdin` recebe um documento JSON em UTF-8 até o fim da entrada. `--inspect` aplica e valida as operações sem abrir janela. A resposta é uma única linha JSON. Não existe sessão persistente entre processos. Para continuar uma edição, envie `data.state` como o próximo `state`.

## Executar

Na raiz, depois de `cargo build --locked`, use o [exemplo de dois objetos](../examples/scenes/pair.json). Escolha um destino novo para a captura.

PowerShell:

```powershell
$scene = Get-Content examples/scenes/pair.json -Raw
$result = $scene | .\target\debug\cryless.exe scene --stdin --inspect | ConvertFrom-Json
if (-not $result.ok) { throw $result.error.cause }
$request = @{
    schema = 1
    state = $result.data.state
    ops = @(@{ op = 'remove'; id = 'left' })
}
$request | ConvertTo-Json -Depth 12 | .\target\debug\cryless.exe scene --stdin --capture single.ppm
```

Linux:

```sh
target/debug/cryless scene --stdin --inspect < examples/scenes/pair.json
target/debug/cryless scene --stdin --capture pair.ppm < examples/scenes/pair.json
```

Omitir `--stdin` mantém a demonstração Orbit. `cryless scene --inspect` devolve o estado inicial dela. Cenas fornecidas pelo agente usam a câmera estática especificada. `--inspect` não aceita opções de captura, contagem ou backend.

## Entrada

```json
{
  "schema": 1,
  "state": {
    "id": "principal",
    "camera": {"position":[3,3,6],"target":[0,0,0],"fov_y_degrees":40},
    "objects": []
  },
  "ops": [
    {"op":"add","object":{"id":"alvo","transform":{"position":[0,0,0],"rotation_degrees":[0,0,0],"scale":[1,1,1]}}},
    {"op":"transform","id":"alvo","transform":{"position":[0,0,0],"rotation_degrees":[0,30,0],"scale":[1,1,1]}},
    {"op":"camera","camera":{"position":[4,2,6],"target":[0,0,0],"fov_y_degrees":50}}
  ]
}
```

- `ops` é opcional. A ordem é significativa. `add` exige um ID livre. `transform` substitui a transformação completa. `camera` substitui a câmera completa. `{"op":"remove","id":"alvo"}` remove pelo ID. Índices da lista não são identificadores.
- IDs da cena e dos objetos aceitam 1 a 64 caracteres ASCII alfanuméricos, hífen e sublinhado. IDs de objetos são únicos por cena e distinguem maiúsculas de minúsculas.
- Vetores XYZ usam f32, com Y para cima. Cada objeto é um cubo texturizado com lado inicial 2 e origem no centro. Aplica-se escala local, rotações em graus nos eixos X, Y e Z nessa ordem e, por último, translação. Posições e alvo aceitam componentes entre −1000 e 1000, rotações entre −360 e 360 e escalas entre 0,001 e 100.
- A câmera é perspectiva. O campo vertical aceita de 10 a 120 graus. A distância no plano XZ entre posição e alvo deve ser pelo menos 0,001 para definir o eixo horizontal.
- Cada pedido admite até 65.536 bytes, 128 operações e 32 objetos em qualquer passo. Campos desconhecidos, referências ausentes e estados inválidos interrompem o lote inteiro antes da criação da janela. Nenhuma operação lê caminhos, executa comandos ou carrega shaders externos.

## Resultado e recuperação

Em sucesso, saída 0, `data.state` é o estado efetivo. A inspeção devolve `frame: 0`. Na renderização, a resposta inclui o último quadro e os [diagnósticos gráficos](DEVELOPMENT.md#cena-orbit). A captura é definida pelo chamador na CLI, fora do JSON. O arquivo deve ser novo e estar em diretório confiável.

Falhas de entrada saem com código 2 e `error.stage` igual a `input`. Verifique `error.code` (input, input_limit, invalid_json, schema, invalid_scene, invalid_id, invalid_transform, invalid_camera ou not_found), causa e ação. Erros de leitura do JSON incluem linha e coluna. Erros semânticos de operação incluem `operation_index` a partir de zero. Reenvie o pedido corrigido com o último estado válido. Nenhum estado parcial é devolvido.
