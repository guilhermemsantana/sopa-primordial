# Sopa Primordial

Laboratório de vida artificial 2D com cara de jogo. Você define as regras físicas
do universo (quem atrai quem, a que distância, quão viscoso é o meio, quão quente)
e assiste partículas se organizarem em aglomerados e estruturas.

O universo roda continuamente num servidor local em Rust; a interface web só
assiste e controla. Fechar o navegador não pausa nada. Desligar o servidor salva
tudo, e ao religar ele continua exatamente de onde parou.

> **Estado atual: fase 1 (MVP).** Motor determinístico com matriz de interação,
> servidor WebSocket, visualização WebGL2 e salvar/retomar. Ligações, química,
> editor de regras, linha do tempo e ramos chegam nas próximas fases.

## Instalação no macOS

1. **Ferramentas de linha de comando da Apple** (se ainda não tiver):
   ```sh
   xcode-select --install
   ```
2. **Rust** via rustup:
   ```sh
   curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
   ```
   A versão exata do compilador está fixada em `rust-toolchain.toml` e é
   instalada automaticamente no primeiro build.
3. **Node.js 20 ou mais novo** (para compilar a interface):
   ```sh
   brew install node
   ```

## Como rodar

```sh
cargo run --release
```

Abra **http://127.0.0.1:7878** no Safari ou no Chrome.

No primeiro uso, o comando compila a interface (via `npm`) e cria o universo
`worlds/primeiro` com 20 mil partículas e uma semente aleatória (que fica
gravada). Nas próximas vezes ele retoma esse universo.

Para parar, `Ctrl+C` no terminal: a simulação termina o tick atual, grava um
snapshot e fecha a cadeia de eventos.

### Opções

```sh
cargo run --release -- --mundo outro                    # abre ou cria worlds/outro
cargo run --release -- --mundo grande --particulas 50000
cargo run --release -- --mundo fixo --semente 42 --tipos 8 --paredes
cargo run --release -- --ajuda
```

`--particulas`, `--semente`, `--tipos` e `--paredes` só valem na criação de um
universo novo; depois disso tudo vem do disco.

### Controles

| Ação | Como |
| --- | --- |
| Rodar / pausar | botão ou **espaço** |
| Avançar um tick | **Passo** ou tecla **.** |
| Velocidade | 1x (30 ticks/s), 10x, Máx |
| Mover | arrastar |
| Zoom | roda do mouse ou pinça no trackpad |
| Enquadrar o mundo | **Enquadrar**, tecla **f** ou duplo clique |
| Snapshot agora | **Salvar snapshot** ou tecla **s** |

### Modo de desenvolvimento (hot reload na interface)

Em dois terminais:

```sh
SOPA_PULAR_WEB=1 cargo run --release   # servidor, sem recompilar a interface
cd web && npm install && npm run dev   # Vite em http://localhost:5173
```

Abra http://localhost:5173. Mudanças em `web/src` aparecem na hora; o Vite repassa
o WebSocket para o servidor na porta 7878.

## Testes

```sh
cargo test --workspace --release   # motor, protocolo, persistência
cd web && npm test                 # decodificação de frames
cargo bench -p sopa-motor          # ticks/s com 10, 20 e 50 mil partículas
```

Os testes mais importantes:

- `crates/sopa-motor/tests/determinismo.rs`: mesma semente dá o mesmo hash
  BLAKE3 do estado, rodando duas vezes e com 1 ou 8 threads, nas duas bordas.
- `crates/sopa-persistencia/src/universo.rs`: salvar → encerrar → reabrir →
  continuar dá o mesmo hash que rodar direto; uma queda sem encerramento é
  recuperada reaplicando os eventos gravados.
- `crates/sopa-persistencia/src/cadeia.rs`: adulterar um bloco é detectado.

O relatório do benchmark fica em `target/criterion/report/index.html`.

## Estrutura do projeto

```
crates/
  sopa-motor/          biblioteca da simulação (sem rede nem disco)
  sopa-protocolo/      mensagens JSON + frame binário; gera os tipos TypeScript
  sopa-persistencia/   cadeia de eventos (SQLite), snapshots (zstd), pasta do universo
  sopa-servidor/       binário: thread da simulação, axum/WebSocket, interface embutida
web/                   interface TypeScript + Vite + Preact + WebGL2
worlds/                seus universos (fora do git)
```

Os tipos em `web/src/tipos/` são gerados a partir do Rust; para atualizá-los
depois de mudar `sopa-protocolo` ou as regras, rode `cargo test -p sopa-protocolo`.

## Onde ficam os dados

Cada universo tem uma pasta própria em `worlds/<nome>/`:

```
mundo.toml              nome, versão do formato, ramo ativo, política de snapshots
cadeia.sqlite           cadeia de eventos encadeada por hash + índice de snapshots
snapshots/principal/    <tick>-<hash>.sopa.zst (estado completo comprimido)
.trava                  impede dois servidores no mesmo universo
```

- Snapshots automáticos a cada 5 minutos, mais um ao encerrar. São mantidos os
  10 automáticos mais recentes; ajuste em `mundo.toml`.
- Toda mudança de regra é gravada na cadeia **antes** de ser aplicada.
- Se o servidor cair sem `Ctrl+C`, ao religar ele carrega o último snapshot e
  reaplica os eventos gravados depois dele, retomando do último ponto registrado.
- Para fazer backup de um universo, copie a pasta com o servidor parado.

## Determinismo

Mesma build + mesma plataforma + mesma semente + mesmas regras + mesmos eventos
= mesmo estado, bit a bit, com qualquer número de threads. Para isso o motor:

- calcula a força de cada partícula sozinha, percorrendo vizinhos numa ordem fixa
  (sem somas de ponto flutuante entre threads);
- usa um gerador aleatório por contador: o ruído de uma partícula é função de
  (semente, tick, id), não da thread que a calcula;
- soma valores globais em blocos de tamanho fixo, combinados em ordem;
- usa `libm` (Rust puro) para funções como `exp` e `cos`, em vez da biblioteca do sistema;
- proíbe `HashMap`/`HashSet` e `mul_add` no motor (via `clippy.toml`).

**Limitação:** não há garantia bit a bit entre versões diferentes do compilador
ou do motor, nem entre arquiteturas (ex.: Mac Intel vs. Apple Silicon). Snapshots
e blocos guardam a versão do motor para que divergências possam ser apontadas.

## Criando novas regras

Nesta fase, as regras nascem aleatórias a partir da semente (`--semente`). Elas
ficam em `crates/sopa-motor/src/regras.rs`: uma matriz `tipos x tipos` de
`Interacao { forca, raio }` (força de -1, repulsão, a 1, atração) e a `Fisica`
do meio (`dt`, meia-vida do atrito, fator de força, núcleo repulsivo,
temperatura). Mudanças de regra pelo WebSocket já viram eventos na cadeia; o
editor visual e os presets chegam nas fases 4 e 5.
