# Sopa Primordial

Laboratório de vida artificial em 3D com cara de jogo. A simulação parte da química
da Terra primitiva (a sopa de Oparin e Haldane) e, fase a fase, deve chegar ao
mundo de RNA, às protocélulas e a um ecossistema.

O universo roda continuamente num servidor local em Rust; a interface web só
assiste e controla. Fechar o navegador não pausa nada. Desligar o servidor salva
tudo, e ao religar ele continua exatamente de onde parou.

> **Estado atual: fase 2, mundo de RNA.** Moléculas reagem numa costa
> primitiva em 3D: raios fazem HCN e formaldeído (Miller–Urey), a chuva os leva ao
> mar, onde surgem aminoácidos (Strecker), açúcares (formose), bases e
> nucleotídeos. Polímeros (RNA, peptídeos) e lipídios vieram na etapa 2; na etapa
> 3a as fitas de RNA ganharam sentido, pareamento de bases e cópia por molde; na
> 3b, ribozimas, linhagens e a detecção da transição para a fase 2. O
> Particle Life original continua disponível como "modo livre".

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
`worlds/terra-primitiva` a partir de `config/terra-primitiva.toml` (embutido no
executável). Nas próximas vezes ele retoma esse universo.

O mundo é um bloco 3D de 480 x 300 x 480 unidades. A versão 2D anterior continua
disponível: `--2d` cria um universo novo a partir de
`config/terra-primitiva-2d.toml` (ou do modo livre em 2D), e universos 2D que já
existem abrem normalmente.

Para parar, `Ctrl+C` no terminal: a simulação termina o tick atual, grava um
snapshot e fecha a cadeia de eventos.

### Opções

```sh
cargo run --release -- --mundo outro                       # outra Terra primitiva
cargo run --release -- --mundo seca --config config/minha.toml --semente 42
cargo run --release -- --mundo livre --modo-livre --particulas 50000 --paredes
cargo run --release -- --mundo plano --2d                  # a costa em 2D, como antes
cargo run --release -- --ajuda
```

`--config`, `--semente` e as opções do modo livre só valem na criação de um
universo novo; depois disso tudo vem do disco. O arquivo de configuração inteiro
é copiado para o bloco gênese, então editar o TOML não muda universos que já existem.

### Controles

| Ação | Como |
| --- | --- |
| Rodar / pausar | botão ou **espaço** |
| Avançar um tick | **Passo** ou tecla **.** |
| Velocidade | 1x (30 ticks/s), 10x, Máx |
| Girar em volta | arrastar com o botão esquerdo (ou um dedo) |
| Deslizar a câmera | arrastar com o botão direito, o do meio ou com **Shift** |
| Aproximar e afastar | roda do mouse ou pinça no trackpad (vai em direção ao cursor) |
| Voar | **W A S D** ou setas; **Q** desce e **E** sobe; **Shift** acelera |
| Ver uma molécula | clique nela: o cartão mostra espécie, grupo, massa, zona e coordenadas |
| Ir até a molécula e seguir | duplo clique nela, tecla **c** ou **Ir até ela e seguir** no cartão |
| Soltar a seleção | **Esc** ou o **x** do cartão |
| Enquadrar o mundo | **Enquadrar**, tecla **f** ou duplo clique no vazio |
| Snapshot agora | **Salvar snapshot** ou tecla **p** |
| Intervir (química) | escolha a espécie e a quantidade em **Intervenção**, clique em **Injetar** e depois no mundo |

## A química da fase 1

O mundo é um bloco de costa cercado de paredes nos seis lados: a praia ocupa a
faixa da esquerda em toda a profundidade e o mar aberto vai até a direita. A
superfície da água é uma lâmina translúcida com ondas; as fontes hidrotermais
são chaminés de rocha no fundo, com colunas de calor. De cima para baixo:

| Zona | Cor | O que acontece |
| --- | --- | --- |
| Atmosfera | cinza escuro | CH4, NH3, CO2 e H2; raios (clarão branco) fazem HCN, formaldeído, acetaldeído, acetileno e cianamida; o UV destrói NH3; o H2 escapa pelo topo |
| Poças (praia, à esquerda) | verde-azulado | secam e molham num ciclo; na secagem, condensações (nucleosídeos, nucleotídeos, citosina, guanina) ficam muito mais prováveis |
| Argila (sob as poças) | marrom | pouca água livre e superfície mineral: favorece fosforilação |
| Oceano | azul escuro | água livre: Strecker (aminoácidos), formose (açúcares); a hidrólise desfaz nucleosídeos e nucleotídeos |
| Fontes hidrotermais (fundo) | avermelhado | quentes, com H2 e Fe: reduzem CO2 a CO e formaldeído; o calor destrói aminoácidos e ribose |

Cada partícula é uma molécula, desenhada como uma esfera iluminada; a névoa
deixa as distantes mais apagadas, para dar profundidade. As cores seguem o grupo: precursores e íons em
tons apagados; aminoácidos laranja, açúcares amarelos, bases ciano, nucleosídeos
verdes, nucleotídeos rosa, intermediários roxos. Moléculas maiores são desenhadas maiores.

### O que observar (10 minutos a 1x, ou 1 minuto em Máx)

- Clarões na atmosfera seguidos de produtos caindo com a chuva.
- Uma faixa colorida logo abaixo da superfície da água: é onde a chuva deposita
  HCN e aldeídos, e onde aparecem os primeiros aminoácidos e açúcares.
- No painel da esquerda, as curvas de aminoácidos, açúcares, bases e nucleotídeos
  subindo, e a tabela **Onde estão** mostrando em que zona cada grupo se acumula.
- Os nucleotídeos que aparecem são quase todos de pirimidina (CMP, UMP), pela
  rota de Sutherland. As purinas (adenina, guanina) dependem de HCN concentrado,
  que é raro no mar diluído: isso é o "problema da concentração" real.
- **Erro de massa** fica perto de zero (só arredondamento): a massa se conserva
  em toda reação, contando a água e os gases que saem.

### Parâmetros para ajustar (em uma cópia de `config/terra-primitiva.toml`)

| Se... | Ajuste |
| --- | --- |
| quase nada acontece | `[energia] raio_probabilidade` (mais raios) ou `[fisica] ruido` (moléculas se encontram mais) |
| a atmosfera esgota rápido | as `[[injecao]]` de CH4 e NH3 (vulcanismo) |
| quer ver purinas | `probabilidade` de `dimero_hcn` ou injete HCN numa poça pela interface |
| quer poças mais secas | `[ambiente] poca_agua_min` (mais baixo) ou `poca_periodo` |
| tudo some no oceano | `probabilidade` das reações `hidrolise_*` |

Depois rode com `--mundo novo-nome --config sua-copia.toml`. Para testar sem
interface e ver as contagens por zona:

```sh
cargo run --release -p sopa-motor --example quimica -- config/terra-primitiva.toml 18000 1000
```

As taxas são **comprimidas**: a ordem relativa entre reações rápidas e lentas é
preservada, os valores absolutos não. Cada reação e espécie do TOML tem uma
justificativa com a referência da química real.

## Polímeros e lipídios (etapa 2, fase 1b)

Moléculas agora podem se ligar umas às outras por **ligações covalentes**: cada
partícula tem uma valência (0 a 2) e a ligação é uma mola que mantém as duas
encostadas. Com valência no máximo 2, toda molécula é uma cadeia linear, e a
ordem das partículas ao longo das ligações é a **sequência**.

| Tipo de ligação | Entre | Onde se forma | Onde quebra |
| --- | --- | --- | --- |
| `fosfodiester` (RNA) | AMP, GMP, CMP, UMP | poças secando e argila (montmorilonita, Ferris) | em água livre, mais no calor; protegida na argila |
| `peptidica` | glicina, alanina, serina | poças secando e argila | bem mais devagar que o RNA |
| `carbono_carbono` | contas do ácido graxo | não se forma (o ácido graxo chega pronto) | não quebra |

Formar uma ligação libera uma água (condensação) e quebrar consome uma, então a
massa continua fechando. A taxa de formação cai com (atividade da água)⁻⁴:
mais de 100 vezes menor no mar do que numa poça seca.

Os **ácidos graxos** (ácido decanoico, C10) são três partículas ligadas: uma
cabeça polar (verde-água) e duas contas de cauda hidrofóbica (creme). Chegam
pelas fontes hidrotermais (síntese do tipo Fischer–Tropsch) e, mais devagar,
por meteoritos nas poças; saem por sedimentação. Ninguém manda as caudas se
juntarem: a atração hidrofóbica entre caudas e a repulsão entre cauda e água
bastam para formar **micelas** com as caudas por dentro. Testei também o modelo
de duas contas (cabeça + uma cauda): ele quase não agrega, como prevê a
literatura de modelos grosseiros (Cooke–Deserno), então o padrão é três.

A argila **adsorve** nucleotídeos (pontes de Mg²⁺ com o fosfato): eles perdem
mobilidade lá e se acumulam no sedimento, onde as cadeias ficam protegidas da
hidrólise.

### O que observar

- No painel, a seção **Polímeros e lipídios**: maior cadeia de RNA e de
  peptídeo ao longo do tempo, lipídios em agregados e uma tabela com as cadeias
  de 8 ou mais elos por zona (poça, argila, mar).
- Dê zoom (roda do mouse) perto das fontes: os ácidos graxos aparecem como três
  bolinhas ligadas por um traço, e as micelas como aglomerados com as cabeças
  verdes por fora. As bolinhas encolhem no zoom para as ligações aparecerem.
- Peptídeos de 8+ elos aparecem sozinhos nas poças e na argila.
- O RNA também cresce sozinho: entre ~90 e ~150 mil ticks surgem cadeias de 8
  a 16 elos na argila e nas poças, e quase nunca no mar aberto. Para isso o
  tempo da rota até os nucleotídeos está comprimido (taxas marcadas com "Tempo
  comprimido" na `justificativa` do TOML), e os nucleotídeos têm carga efetiva
  -1, porque com -2 a repulsão elétrica impedia que se encostassem.
- Para acelerar ainda mais, injete nucleotídeos na argila: escolha **CMP** em
  Intervenção, quantidade 300, clique em **Injetar** e depois na faixa marrom
  sob as poças. Em ~10 mil ticks aparecem cadeias de 10 a 16 elos. A
  intervenção fica gravada na cadeia de eventos.

### Parâmetros para ajustar

| Se... | Ajuste |
| --- | --- |
| o RNA não cresce | a `carga` dos nucleotídeos (AMP, GMP, CMP, UMP), `[[ligacao]] fosfodiester` → `[ligacao.formacao] probabilidade`, ou a oferta de nucleotídeos (`nucleosideo_c`, `ureia`, `formacao_cianamida`) |
| as cadeias quebram rápido demais | `[ligacao.quebra] probabilidade` de cada ligação |
| lipídios demais (fica lento) | `[[injecao]] acido_graxo` ou os `[[sumidouro]]` |
| as micelas não se formam | `[forcas] hidrofobica` ou a `rigidez` da espécie `cauda` |

Bancada de lipídios, sem interface (compara 3 e 2 contas):

```sh
cargo run --release -p sopa-motor --example lipidios -- 400 6000 150 3
cargo run --release -p sopa-motor --example lipidios -- 400 6000 150 2
```

Química sem interface (a segunda linha com intervenção):

```sh
cargo run --release -p sopa-motor --example quimica -- config/terra-primitiva.toml 150000 30000
INJETAR=CMP,300,200,280,80,1000 cargo run --release -p sopa-motor --example quimica -- config/terra-primitiva.toml 30000 10000
```

## Mundo de RNA (etapa 3a, início da fase 2)

As fitas de RNA agora têm **sentido**: cada nucleotídeo guarda quem vem antes
(ponta 5') e quem vem depois (ponta 3'), e a sequência é lida de 5' para 3'.
Cada nucleotídeo também tem uma vaga de **pareamento de bases**, separada das
ligações covalentes:

| Par | Estabilidade | Observação |
| --- | --- | --- |
| G–C | 3 | três pontes de hidrogênio |
| A–U | 2 | duas pontes |
| G–U | 1 | oscilante (wobble), principal fonte de erro |
| outros | 0,3 | quase não ficam |

O par se forma no contato (pelo menos um dos dois numa cadeia) e solta com
chance proporcional a exp(−estabilidade). Pares vizinhos na mesma dupla somam
**empilhamento**, Mg²⁺ estabiliza e o **calor separa** (Arrhenius): perto das
fontes e nas poças secando ao sol as duplas se abrem. É o ciclo térmico que
separa a cópia do molde.

**Cópia guiada por molde.** Dois nucleotídeos pareados em posições vizinhas de
uma fita se ligam 20 vezes mais fácil, já na orientação antiparalela. A chance
cai com o quadrado da qualidade de cada par, então um mau pareamento trava a
ligação: na bancada, ~84% das ligações juntam duas letras certas (~8% de erro
por letra, na faixa da cópia sem enzima medida em laboratório), e a cópia da
cópia volta a ser trechos da fita original.

**De onde vêm as letras.** As pirimidinas (C, U) seguem a rota de Powner e
Sutherland da etapa 2. As purinas (A, G) ganharam a rota da **formamida** nas
poças secando (HCN + água → formamida → oligômeros → DAMN → AICN → adenina),
que é lenta e rara, como na química real. Para o mundo de RNA ter as quatro
letras sem intervenção, as poças recebem uma injeção contínua e documentada de
**nucleotídeos ativados** (`[[injecao]]` AMP, GMP, CMP, UMP no TOML), como se
viessem de uma química de ativação que não simulamos.

### O que observar

- No painel, a seção **Mundo de RNA**: nucleotídeos livres por letra, pares de
  bases agora e cópias por molde (com a fração certa).
- Clique numa fita de RNA: o cartão mostra a sequência 5'→3' e, embaixo, a fita
  pareada com ela, letra a letra. Os pares de bases aparecem como traços finos
  e claros entre as fitas.
- No mundo 3D padrão, em ~20 mil ticks há dezenas de pares e as primeiras
  cópias por molde, quase todas nas poças e na argila e quase nunca no mar.
- Para acelerar, injete nucleotídeos numa poça pela **Intervenção** (fica
  gravado na cadeia de eventos), ou rode as bancadas de
  `crates/sopa-motor/tests/rna.rs`.

### Parâmetros para ajustar (`[pareamento]` no TOML)

| Se... | Ajuste |
| --- | --- |
| as cópias são raras | `fator_molde` (multiplica a ligação guiada) |
| as cópias erram demais | `outros` e `estabilidade.GU`, ou baixe `fator_molde` (dá tempo de o par errado soltar) |
| as duplas não se separam | `aquecimento_secagem`, `energia_ativacao` ou `quebra` |
| as duplas não se formam | `probabilidade`, `empilhamento` ou `estabilizadores` |

## Ribozimas, linhagens e a transição para a fase 2 (etapa 3b)

**Dobramento.** Cada fita de RNA livre dobra sobre si mesma pelo algoritmo de
Nussinov (maximiza os pares G–C, A–U e G–U, com laço mínimo de 3 letras). O
dobramento é função só da sequência, então a mesma sequência tem sempre a mesma
estrutura e a mesma atividade.

**Grampos competem com o pareamento.** Abaixo de 335 K, as bases da haste de um
grampo (3+ pares seguidos) ficam presas na própria fita e não pareiam com outra.
É o dilema real do mundo de RNA: fitas muito estruturadas são más moldes, mas
são elas que catalisam. Nas poças secando ao sol e perto das fontes o grampo
derrete e a fita pode ser copiada.

**Ribozimas por motivo** (`[[ribozima]]` no TOML). Uma fita livre cujo dobramento
tem um grampo com o motivo no laço vira ribozima e age na sua célula:

| Ribozima | Motivo | Efeito |
| --- | --- | --- |
| ligase | grampo com laço GAAA | cópia por molde 100× mais rápida |
| peptidil-transferase | grampo com laço UUCG | formação de peptídeos 5× mais rápida |

É uma abstração: ribozimas reais têm dezenas a centenas de letras. Um motivo
curto num grampo estável faz o papel delas, para que possam surgir por acaso em
fitas de 10 a 20 letras e ser selecionadas.

**Linhagens.** Cada nucleotídeo guarda de que fita faz parte e qual molde o
guiou na cópia. Uma fita que serve de molde vira a raiz de uma família; uma fita
livre com 6+ letras, metade ou mais ligadas por um molde e complementar a ele
(70% das letras), vira um registro filho, uma geração depois. Cópias parciais
contam.

**Transição para a fase 2.** Quando uma família chega à geração 3 de cópias e
mantém cópias vivas sem interrupção por 20 mil ticks (`[linhagens]` no TOML), o
servidor grava um **marco** na cadeia de eventos e um snapshot rotulado
"transição para a fase 2". O marco não muda o mundo; o replay o ignora.

### O que observar

- Seção **Replicadores** no painel: ribozimas ativas (células), as famílias com
  mais cópias vivas (★ = tem ribozima) e a **árvore de linhagens** da família
  escolhida (clique numa linha). Bolinhas verdes têm cópias vivas; contorno
  amarelo é ribozima. Passe o mouse para ver a sequência.
- Para semear replicadores (intervenção gravada na cadeia): em Intervenção,
  escolha **ribozima ligase (GGGCGAAAGCCC)**, quantidade 300, e injete numa poça.

```sh
# sem intervenção e com 300 ligases numa poça no tick 1000
cargo run --release -p sopa-motor --example quimica -- config/terra-primitiva.toml 40000 5000
INJETAR=ribozima_ligase,300,200,280,80,1000 cargo run --release -p sopa-motor --example quimica -- config/terra-primitiva.toml 40000 5000
```

## Modo de desenvolvimento (hot reload na interface)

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
- `crates/sopa-motor/tests/quimica.rs`: nucleotídeo só se forma com base,
  ribose e fosfato (nunca com duas peças); hidrólise é muito mais frequente em
  água livre que no seco; sem energia local nenhuma reação endérgica acontece;
  toda reação e a simulação inteira conservam massa; a química é determinística
  com 1 ou 8 threads.
- `crates/sopa-motor/tests/ligacoes.rs`: o RNA se forma na secagem e quase não
  em água livre; um dímero hidrolisa mais em água livre; ligações respeitam a
  valência, são simétricas e nunca fecham ciclos; a massa se conserva com
  ligações; ácidos graxos soltos formam agregados com as caudas por dentro.
- `crates/sopa-motor/tests/rna.rs`: uma fita injetada tem sentido e sequência;
  o molde guia cópias complementares antiparalelas com fidelidade alta; duas
  rodadas de cópia restauram o original; o calor separa as duplas; o motivo
  da ligase só aparece na fita certa; a ligase acelera a cópia; as linhagens
  registram quem copiou quem (com ciclos térmicos, como uma PCR).
- `crates/sopa-motor/src/quimica/dobramento.rs` e `linhagens.rs`: estruturas
  conhecidas do Nussinov; a transição exige gerações e continuidade.
- `crates/sopa-persistencia/src/snapshot.rs`: pares de bases salvam e continuam
  iguais; um snapshot v4 abre na v5.

O relatório do benchmark fica em `target/criterion/report/index.html`.

## Estrutura do projeto

```
crates/
  sopa-motor/          biblioteca da simulação (sem rede nem disco)
    src/quimica/       espécies, ambiente, energia, reações, métricas
  sopa-protocolo/      mensagens JSON + frame binário; gera os tipos TypeScript
  sopa-persistencia/   cadeia de eventos (SQLite), snapshots (zstd), pasta do universo
  sopa-servidor/       binário: thread da simulação, axum/WebSocket, interface embutida
config/                configurações da química (terra-primitiva.toml)
web/                   interface TypeScript + Vite + Preact + WebGL2
worlds/                seus universos (fora do git)
```

`config/terra-primitiva-2d.toml` é a mesma química na fatia 2D. Em 3D, com a
mesma distância média entre moléculas, cada uma encosta em menos vizinhas por
tick; `[fisica] encontros` compensa isso multiplicando as reações de par.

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

Na química, tudo está no TOML: espécies (massa, carga, hidrofobicidade, raio,
fase), reações (reagentes, produtos, subprodutos não simulados, energia de
ativação, custo de energia, probabilidade, catalisadores, fatores por zona, UV,
dependência da água), ambiente, energia, fontes e composição inicial. O
carregador recusa reações que não conservam massa. As forças entre moléculas
saem das propriedades (cargas opostas se atraem, hidrofóbicas se juntam).

No modo livre (`--modo-livre`), as regras nascem aleatórias a partir da semente:
uma matriz `tipos x tipos` de `Interacao { forca, raio }` e a `Fisica` do meio,
em `crates/sopa-motor/src/regras.rs`.
