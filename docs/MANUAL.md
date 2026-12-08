# Anakin — o manual

> now this is podracing

Uma central para trabalhar com vários Claude Code ao mesmo tempo, no jeito do i3: a janela é terminal de ponta a ponta, com uma barra fina em cima. Cada contexto de trabalho (hermes, wallet…) é uma **sessão** com seus **terminais**. Por baixo, os terminais rodam num **tmux** próprio: fechar a janela não mata nada. O comando continua sendo `aic`.

O tema é Anakin Skywalker, o cavaleiro Jedi: azul do sabre, areia de Tatooine. O desenho, o boneco e o som são originais, sem imagens ou gravações dos filmes.

## Primeiros passos

1. **Ctrl+B B** abre uma sessão nova (escolha a pasta ou um worktree). **Ctrl+B c** põe mais um Claude nela e **Ctrl+B %** abre um shell ao lado, na mesma pasta.
2. **Ctrl+Tab** (ou **Alt+Tab**) anda entre as abas: Tarefas, Sessões e Tokens. **Alt+1..9** vai direto pra sessão N.
3. Esqueceu um atalho? Passe o mouse em cima do que quer: toda dica diz a tecla. **Ctrl+Space** (ou **Ctrl+B ?**) mostra todos, agrupados.

## A barra

Em cima, centralizadas, sempre as três abas: **Tarefas · Sessões · Tokens**.

Na aba **Sessões** aparece uma segunda linha, também centralizada, com as sessões numeradas e o **+**:

- a da tela fica sublinhada; a que acabou ou precisa de você fica colorida; a que está trabalhando ganha um ponto verde;
- clique direito numa sessão: renomear, arranjo, mover, fechar;
- à esquerda, os **workspaces**, só quando há mais de um;
- à direita, o **terminal em foco**: estado, nome, modelo, contexto usado, branch (e `±N` arquivos mudados) e custo.

Worktrees, Changes, Config e Ajuda abrem pelo prefixo ou pela paleta, e o nome da tela aparece na segunda linha enquanto estiver aberta. **Ctrl+B x** volta pros terminais.

## Sessões e terminais

Sessão é o que aparece na barra; terminal é cada Claude ou shell dentro dela.

- **Ctrl+B x** fecha **só o terminal em foco**: o foco vai pro vizinho e a sessão continua. Quando o último terminal fecha, a sessão some da barra, como um workspace vazio do i3.
- **Ctrl+B &** fecha a sessão inteira, com todos os terminais.
- Digitar `exit` num shell fecha o terminal. Se um Claude sair, a tela oferece reabrir.
- **Ctrl+Alt+→ / ←** (ou **Ctrl+B > / <**) vai pra próxima sessão / anterior; **Ctrl+B o / O** pro próximo terminal.
- **Ctrl+B Space** troca o arranjo: lado a lado → principal → empilhado → grade. **Ctrl+B z** maximiza o terminal.
- **Ctrl+B R** renomeia a sessão, **Ctrl+B r** o terminal. **Ctrl+B { }** move a sessão na barra.
- Clique direito no terminal: dividir, maximizar, renomear, reiniciar, fechar.

## O prefixo

Aperte **Ctrl+B**, solte e aperte a tecla. A barra acende **Ctrl+B** enquanto espera; funciona com o terminal focado.

| Tecla | Ação |
| --- | --- |
| `B` | nova sessão |
| `c` | novo Claude nesta sessão |
| `%` ou `"` | novo terminal ao lado |
| `x` | fecha o terminal em foco (numa outra tela, volta pros terminais) |
| `&` | fecha a sessão inteira |
| `h j k l` ou setas | ←/→ andam entre terminais, ↑/↓ entre sessões |
| `o` / `O` | próximo / anterior terminal |
| `n` / `p` | próxima / anterior aba (como Ctrl+Tab) |
| `>` / `<` | próxima / anterior sessão |
| `z` | maximiza / restaura o terminal |
| `a` | vai pra próxima que precisa de você |
| `Space` | muda o arranjo dos terminais |
| `r` / `R` | renomeia o terminal / a sessão |
| `{` / `}` | move a sessão na barra |
| `e` | notas do terminal em foco |
| `t` | tarefas (já escrevendo uma nova) |
| `u` | tokens |
| `s` | volta pros terminais |
| `g` `G` `,` | Worktrees, Changes, Config |
| `/` | pesquisar nas configurações |
| `1` a `9`, `(` `)`, `Tab` | workspace N, anterior/próximo, voltar pro de antes |
| `w` `W` `$` | lista, novo e renomear workspace |
| `L` / `m` | conversa com o Anakin / falar com ele por voz |
| `Y` / `A` | reiniciar o Anakin / mostrar ou esconder o boneco |
| `F` | menu do boneco: escolher uma animação pra rodar agora |
| `:` | paleta de comandos |
| `?` | catálogo de atalhos |
| `[` | solta o teclado do terminal |
| `Ctrl+B` | manda um Ctrl+B de verdade pro terminal |
| `Esc` | cancela |

O prefixo e cada tecla mudam em **Config › Atalhos** ou no `~/.config/aic/keybinds.toml`:

```toml
[prefix]
close_focused = "q"
focus_left = ["h", "←"]
```

## Tarefas

Uma lista à parte, sem ligação nenhuma com sessões ou terminais. Na barra, embaixo das abas, tem **Farol · Estudo · Concluídas** (`c` passa de uma pra outra).

**Ctrl+B t** abre com o cursor no campo. O campo da data entende `hoje`, `amanhã`, `sex`, `15/11`, `+3` (vazio = sem data), e `@sexta` no meio do texto também vale. **Enter** cria e continua no campo.

**Farol** é um quadro com as colunas lado a lado: **Fazendo | Bloqueadas | Code review | Paradas**, cada uma com contador. Mostra só as tarefas mães (e as tarefas sem subtarefas). **Tarefa nova nasce fazendo**; `f` para e ela vai pra Paradas; `f` de novo puxa de volta pra Fazendo. Não existe mais "não comecei": tarefa que nunca foi começada fica em Paradas. Começar uma tarefa bloqueada tira o bloqueio; bloquear uma que estava sendo feita para ela. Concluir tira do quadro. `h`/`l` pulam pra coluna do lado e `Shift+J`/`Shift+K` mudam a ordem dentro da coluna. A tarefa mostra o chip "▶ fazendo · 2 h" ou "⏸ parada há 3 d" e a data, se tiver.

**Estudo** é o mesmo quadro, só com as tarefas `#estudo`. Elas **saem do Farol**, a menos que você puxe pra Fazendo (`f`): aí aparecem nos dois. Tarefa `#estudo` nasce parada, e a criada com a aba Estudo aberta já ganha a tag.

Concluídas fica agrupada pelo dia em que você concluiu, com a hora, e em cima mostra quantas foram hoje, na semana, no mês e no total.

**Tags**: `#infra` no texto da tarefa nova vira tag, ou `t` numa tarefa pra editar. A tag `#bloqueado` (ou a tecla `b`) deixa a tarefa vermelha e já abre o campo do **motivo** (`Shift+B` edita o motivo depois; desbloquear guarda o motivo pra próxima vez). A tag `#review` (ou a tecla `r`) marca a tarefa como **em code review**: ela ganha a faixa e o chip na cor de atenção, aparece na coluna "Code review" e na contagem da barra. Tarefa que nasce com `#bloqueado` ou `#review` não nasce fazendo. `m` escreve uma descrição. Embaixo do título aparece o motivo (se bloqueada) ou a descrição.

**Subtarefas** são tarefas de verdade, filhas de outra (um nível só): têm status, motivo, data, tags, descrição e code review, com os mesmos atalhos. Subtarefa nova nasce parada. O quadro mostra só as mães; `s` (ou o chip `⏵ 2/6` da linha, ou o `+ sub` que aparece ao passar o mouse) abre as filhas logo abaixo, cada uma com o seu status e motivo, e o campo **+ subtarefa** (**Enter** cria e continua no campo, `@data` e `#tag` valem; `Shift+S` vai direto pra ele). Com a mãe aberta, `j`/`k` anda pelas filhas e todos os atalhos valem nelas. `s` ou `Shift+S` numa filha agem na mãe.

Na linha da mãe: o contador (`2/6`, verde quando tudo foi feito) e um resumo curto das filhas ("1 fazendo · 2 bloqueadas · 1 parada"). O **status da mãe vem das filhas abertas**:

1. alguma filha fazendo → a mãe está **fazendo** (mesmo com as outras bloqueadas);
2. senão, todas as abertas bloqueadas → **bloqueada**, e o motivo mostrado é a lista dos motivos das filhas (mais o da mãe, se tiver);
3. senão, todas as abertas em code review ou bloqueadas (ao menos uma em review) → **code review**;
4. senão, alguma parada → **parada**;
5. senão (nenhuma filha começou ainda) → vale o da própria mãe: como ela nasce fazendo, continua em Fazendo até uma filha começar ou parar; daí em diante quem manda são as filhas;
6. todas concluídas → a mãe mostra **✓ tudo feito · x conclui** (fica em Fazendo); ela não se conclui sozinha.

A mãe pode ser bloqueada à mão (`b`) com motivo próprio, e isso prevalece. Na mãe, `f` para o que está sendo feito (as filhas, ou a própria mãe se nenhuma começou) ou, se ela está parada, começa a primeira filha aberta que não está bloqueada nem em review; `r` vale só nas filhas. Concluir a mãe (`x`) conclui as filhas abertas junto; apagar (`d`) apaga as filhas junto (`u` traz tudo de volta). Em Concluídas, a filha aparece como "Mãe › filha".

**Datas sem ano** (`15/11`, `@01/12`) ficam no ano corrente, mesmo que já tenham passado: a tarefa nasce atrasada. A única exceção é a virada de ano: uma data mais de seis meses pra trás (janeiro escrito em dezembro) vai pro ano que vem. Pra outro ano, escreva: `01/12/27`.

| Tecla (fora do campo) | Ação |
| --- | --- |
| `n` | escrever uma nova |
| `h` / `l` | coluna da esquerda / direita (na mesma altura) |
| `j` / `k` | andar na lista |
| `Shift+K` / `Shift+J` | subir / descer a tarefa dentro da coluna, ou a filha entre as irmãs (a ordem fica salva) |
| `Home` / `End` | mandar a tarefa pro topo / fim do dia (também no menu do botão direito) |
| `x` ou `Espaço` | concluir (em Concluídas, reabre) |
| `e` ou `Enter` | editar o título |
| `<` / `>` | um dia antes / depois |
| `1` `2` `3` `0` | hoje, amanhã, daqui a uma semana, sem data |
| `H` | mandar as atrasadas pra hoje |
| `d`, depois `u` | apagar, desfazer |
| `o` | abrir o link que estiver no título |
| `c` | alternar Farol / Estudo / Concluídas |
| `f` | começar a fazer / parar (vai pra Paradas) |
| `t` | editar as tags (`#a #b`) |
| `b` | bloquear (pede o motivo) / desbloquear |
| `Shift+B` | editar o motivo do bloqueio |
| `r` | mandar pra code review / tirar |
| `m` | descrição |
| `s` / `Shift+S` | abrir/fechar as subtarefas / escrever uma nova |
| `Esc` | voltar pros terminais |

Pelo terminal: `aic add "pagar o boleto @sexta"` (nasce fazendo; `#review`, `#bloqueado` e `#estudo` no texto também valem), `aic add "rodar a migração" --pai <id>` (subtarefa; `aic sub <id> "título"` faz o mesmo), `aic tasks` (em árvore, com o status de cada uma e o derivado da mãe), `aic tasks --json` (cada tarefa com `parent`, `status` — `todo` (nunca começada), `doing`, `paused`, `review`, `blocked`, `all_done`, `done` —, `subtasks` `[feitas, total]` na mãe e `blocked_reasons`), `aic done <id>` (serve pra filha; na mãe conclui as filhas abertas junto), `aic sub <id>` (lista as filhas), `aic sub done|undo|rm <id> <n>` (n começa em 1).

As subtarefas do checklist antigo (dentro da tarefa) viram tarefas filhas sozinhas na primeira vez que o app ou a CLI abrem o banco, com o mesmo título, ordem e concluído. Elas nascem paradas; enquanto nenhuma começa, a mãe fica com o fazendo/parada que ela já tinha.

## Notas

Cada terminal tem a sua nota em Markdown. **Ctrl+B e** abre o painel à direita já com o cursor nela; de novo fecha. Salva sozinha; **Esc** devolve o teclado pro terminal.

## Anakin (assistente)

O próprio Anakin mora no canto da tela: um boneco em pixel art, desenhado pelo app, que anda de vez em quando, acende o sabre vermelho enquanto alguém trabalha, pula quando uma sessão acaba e solta falas num balão ("hermes acabou. Yippee!"). De tempos em tempos ele apronta uma cena curta: duela com o Obi-Wan, dá mortais, levanta um stormtrooper com a Força ou vira Vader e sai dando uns passos pesados. E não é só isso: o resto fica pra você descobrir. As cenas só rodam com a janela em foco e a conversa fechada, e o clique passa direto pelos outros bonecos. Quando a conversa está fechada, é no balão que ele conta o que respondeu.

Clique nele (ou **Ctrl+B L**) e abre a conversa, numa janela flutuante: um Claude sempre aberto. Você pede em português, digitando ou falando, e ele mexe no app por você: cria workspaces, anota tarefas, abre sessões num repo ou worktree com a primeira mensagem já escrita. **Ctrl+B A** esconde o boneco. Botão direito nele (ou **Ctrl+B F**) abre um menu com todas as animações, inclusive as lutas contra quatro rivais; clique numa ou aperte a tecla dela e ela roda na hora, mesmo com a conversa aberta.

> "anota pra eu lembrar: renovar a CNH sexta, comprar ração"
> "abre uma sessão com o card DEV-142 no projeto api"

- **Voz**: `Ctrl+B m` (ou o microfone na conversa) começa a gravar; de novo para, transcreve e manda. `Esc` na conversa descarta. Fora do app, `aic voz` faz o mesmo (bom pra um atalho do i3: `bindsym $mod+v exec aic voz`).
- **Microfone e transcrição**: em Config → Anakin. **whisper.cpp** local (nada sai da máquina), uma **API** no formato da OpenAI (OpenAI ou Groq; chave no `~/.config/aic/.env`) ou um **comando seu** (`{file}` e `{lang}`).
- **A conversa continua**: a sessão tem id fixo e volta com `--resume`. "Conversa nova" (Config → Anakin) começa outra.
- **Como ele opera**: pelo `aic` de linha de comando, que pede ao app aberto por uma caixa de entrada. Os mesmos comandos servem pra você ou pra scripts:

```bash
aic ws new 'Pessoal' --go              # cria workspace (e vai pra ele)
aic ws go pess                          # troca (nome ou começo)
aic add 'renovar CNH @sexta'
aic session --repo api --branch fix/juros -- 'corrija o cálculo de juros'
aic sessions | aic ws ls | aic repos    # o que está aberto
aic anakin --send 'o que tenho pra hoje?'
```

## Workspaces

Conjuntos de sessões separados, como os workspaces do i3. A barra só mostra as sessões do workspace atual; as tarefas são uma lista só. **Ctrl+B W** cria, **Ctrl+B 1..9** troca, **Ctrl+B Tab** volta pro anterior.

## Estados

O app acompanha cada Claude pelos hooks do Claude Code:

| Nome | Quando |
| --- | --- |
| IGNITING | abrindo |
| PODRACING | o Claude está trabalhando |
| MEDITATING | esperando você digitar |
| BAD FEELING | pediu permissão ou fez uma pergunta |
| YIPPEE | terminou e você ainda não olhou |
| HIGH GROUND | o processo morreu |

**Ctrl+B a** pula pra próxima que precisa de você, mesmo em outro workspace. Os hooks, a statusline (que só grava os números da barra, sem imprimir no terminal) e o plugin `aic` só valem nas sessões abertas pelo app: o seu `~/.claude` não é alterado.

## Som e notificações

Um som só: a ignição de um sabre de luz, sintetizada pelo próprio app, quando uma sessão acaba ou precisa de você. A notificação cita a sessão: **hermes acabou**, **wallet precisa de você**. Por padrão só avisa se a janela estiver sem foco ou a sessão não estiver na tela. Quer outro som? Em Config → Som, aponte pra um arquivo seu (`.mp3`, `.ogg`, `.wav`).

## Worktrees, Changes, Tokens, Config

- **Ctrl+B g**, Worktrees: ficam em `<repo>.worktrees/<branch>`. `n` cria, `Enter` abre uma sessão nele, `Delete` remove (a branch fica), `[ ]` troca de repo, `p` faz prune, `r` atualiza.
- **Ctrl+B G**, Changes: arquivos mudados e diff do repo do terminal em foco. `j/k` escolhe, `s`/`u` faz stage/unstage (`Shift+S`/`Shift+U` em todos), `d` descarta, `o` abre um shell na pasta, `f` segue o terminal em foco, `r` atualiza; o commit sai da caixa no topo.
- **Ctrl+B u**, Tokens: limites da conta, uso por sessão e histórico de custo.
- **`aic usage`** (terminal): o mesmo histórico em texto, para um período (`--days N`, padrão 7). Mostra chamadas, sessões, tokens (entrada, cache write, cache read, saída), custo equivalente em API por modelo, p50/p90 do contexto por chamada, quanto foi no Opus 4.8 (em chamadas e em custo), as 5 sessões mais caras e os projetos. Lê `~/.claude/projects/**/*.jsonl`, conta cada resposta uma vez (`message.id` + `requestId`, fica o maior uso visto no streaming) e ignora as `<synthetic>`. Os preços são os da aba Tokens (e do `prices.toml`, se existir). Para várias contas, repita `--config-dir` (`aic usage --config-dir ~/.claude --config-dir ~/.claude-trabalho`): sai o total somado e uma linha por conta. `--json` devolve tudo, por conta e somado.
- **Ctrl+B ,**, Config. **Ctrl+B /** vai direto pra busca: digite `fonte`, `som`, `prefixo`, `workspace 3`.

## Módulos

Tudo além dos terminais liga e desliga em Config → Módulos: tmux, workspaces, Anakin, tarefas, notas, worktrees, Changes, tokens, catálogo de atalhos, som e notificações.

## tmux por baixo

Os terminais rodam num servidor tmux só do app (config em `~/.local/share/aic/tmux.conf`, invisível). Fechar a janela ou o app cair não mata os Claudes: ao abrir de novo, ele reconecta. O seu tmux não é tocado.

## Fechar e reabrir

Sessões e layout são salvos o tempo todo. Ao sair (**Ctrl+Shift+Q**) você escolhe salvar ou não; no próximo início o app oferece reabrir. Para começar limpo uma vez: `aic --fresh`.

## Atalhos diretos

| Atalho | Ação |
| --- | --- |
| Ctrl+Tab / Ctrl+Shift+Tab, Alt+Tab / Alt+Shift+Tab | Próxima / anterior aba: Tarefas → Sessões → Tokens |
| Ctrl+Alt+→ / ← | Próxima / anterior sessão |
| Alt+1 … Alt+9 | Ir pra sessão N |
| Ctrl+Shift+Enter | Nova sessão |
| Ctrl+Shift+N | Novo Claude nesta sessão |
| Ctrl+Shift+T | Novo terminal ao lado |
| Ctrl+Shift+W | Fechar o terminal |
| Ctrl+Shift+X | Fechar a sessão inteira |
| Ctrl+Shift+R / F2 | Renomear o terminal / a sessão |
| Ctrl+PageDown / Ctrl+PageUp | Próximo / anterior terminal |
| Ctrl+Shift+← → ↑ ↓ | Mover o foco |
| Ctrl+Shift+A | Próxima que precisa de você |
| Ctrl+Shift+M | Maximizar o terminal |
| Ctrl+Shift+\\ | Arranjo dos terminais |
| Ctrl+Shift+E | Notas do terminal |
| Ctrl+Shift+Space | Tarefas (escrevendo uma nova) |
| Ctrl+Shift+U / G | Tokens / Worktrees |
| Ctrl+Alt+G | Changes |
| Ctrl+Shift+S | Voltar pros terminais |
| Ctrl+Shift+O | Lista de workspaces |
| Ctrl+Alt+1 … Ctrl+Alt+9 | Ir pro workspace N |
| Ctrl+Shift+PageDown / PageUp | Próximo / anterior workspace |
| Ctrl+Shift+Esc | Soltar o teclado do terminal |
| Ctrl+, | Configurações e atalhos |
| F1 | Este manual |
| Ctrl+Shift+P | Paleta de comandos |
| Ctrl+Shift+= / - / 0 | Aumentar / diminuir / restaurar a fonte |
| Ctrl+Shift+Q | Sair |

No terminal: **Ctrl+Shift+C / Ctrl+Shift+V** copiam e colam, **Shift+Enter** quebra linha no prompt do Claude, **Ctrl+clique** abre link.
