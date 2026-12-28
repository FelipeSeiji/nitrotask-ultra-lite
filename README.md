# NitroTask Ultra Lite 0.3.2

As instruções de compilação abaixo valem para a branch principal. Os pacotes de versões anteriores podem conter auxiliares antigos.

## Renderização adaptativa em v0.3.2

O monitor atualiza a cada segundo durante a interação e a cada dois segundos após três segundos de inatividade. Sob carga alta, o intervalo em repouso sobe para três segundos. A coleta pausa quando o X11 oculta a janela.

## Janela principal

Na janela principal, F2 alterna entre a lista de processos e os recursos. O painel mostra rede, disco, espaço livre e temperaturas disponibilizadas pelo Linux. F3 consulta a GPU NVIDIA com nvidia-smi sob demanda. Esc retorna à lista. O painel integrado dispensa GTK. A execução de nvidia-smi pode consumir memória adicional.

Os executáveis desta versão incluem os atalhos descritos acima.


## Auxiliar em Rust

Mostra taxas de rede e disco, espaço disponível, temperaturas e atividade da GPU quando o driver fornece os dados. O painel GTK3 atualiza a cada três segundos. `nitrotask-sensors --once` usa o comando df e coleta uma amostra no terminal. O painel roda separado do monitor de processos e não inicia em segundo plano.

Depois de instalar o programa principal, execute na raiz do repositório:

```sh
rustc --edition=2021 -O -C strip=symbols sensors.rs -o nitrotask-sensors
install -Dm755 nitrotask-sensors "$HOME/.local/bin/nitrotask-sensors"
```


Linux x86-64 com /proc, páginas de 4 KiB, kernel 5.3+ para sinais, X11 ou XWayland local de 24 bits, fontes 8x13 e 9x15bold. Testado no Debian 13 com KDE. Execute `./nitrotask` ou `./nitrotask --snapshot` para listar os 15 maiores consumidores de memória no terminal. Para instalar no menu use `./instalar.sh` sem sudo. Remova ~/.local/bin/nitrotask e ~/.local/share/applications/nitrotask.desktop para desinstalar.

Compile com `./build.sh` usando rustc 1.85.1, GCC e GNU ld. A versão usa Rust no_std, chamadas diretas ao Linux e protocolo X11. A compilação usa rustc diretamente, sem Cargo. Compatibilidade limitada à primeira tela local, socket /tmp/.X11-unix, autenticação MIT-MAGIC-COOKIE-1 nos primeiros 2 KiB de XAUTHORITY ou ~/.Xauthority. Busca ASCII, nomes exibidos em Latin-1. Janela recomendada de pelo menos 720 × 400.

Digite um nome ou PID e use Esc para limpar. Clique no cabeçalho para ordenar. Role com a roda ou Page Up e Page Down. Selecione a linha e confira o PID. Pausar envia SIGSTOP imediatamente. Selecione novamente para retomar com SIGCONT. Encerrar pede confirmação antes de enviar SIGTERM, que pode ser ignorado. Evite pausar processos essenciais. As ações verificam o usuário, PID e instante de início e usam pidfd.

O histórico guarda 60 amostras. A coleta ocorre a cada segundo durante a interação, a cada dois segundos após três segundos sem interação e a cada três segundos sob pressão de CPU ou memória durante a inatividade. A coleta pausa quando o X11 informa que a janela foi ocultada. CPU é a fração da capacidade total. RAM global usa MemTotal menos MemAvailable. RAM de cada processo usa RSS de /proc/PID/stat. Processos inacessíveis são omitidos. Limite de 65.536 processos. A ordenação por inserção pode ficar lenta em listas muito grandes.

Em 12 leituras de /proc/PID/smaps_rollup a cada 600 ms com janela aberta e cerca de 328 processos, RSS de 72 KiB. O espaço virtual reservado para tabelas é 3.200 KiB, com páginas físicas usadas sob demanda. O RSS pode ultrapassar 100 kB com mais processos ou ambiente diferente. Não inclui fontes e pixmap mantidos pelo servidor X11. Para repetir, inicie ./nitrotask em segundo plano e consulte grep '^Rss:' /proc/$!/smaps_rollup no mesmo shell.
