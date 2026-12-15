#!/bin/bash

# ========================================
# Script: lista.sh
# Descrição: Menu com 10 opções de listas
#            Exceções lidas de excecoes.txt
# ========================================

# Caminho do arquivo de exceções (mesmo diretório do script)
SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
ARQ_EXCECOES="$SCRIPT_DIR/excecoes.txt"

# ----- Lista 1: Pacotes APT instalados (sem os do sistema) -----
lista_1() {
    echo ""
    echo "=== [1] Pacotes APT instalados (sem os do sistema) ==="
    echo ""

    if [ ! -f "$ARQ_EXCECOES" ]; then
        echo "⚠️  Arquivo de exceções não encontrado: $ARQ_EXCECOES"
        echo ""
        return 1
    fi

    # Lê exceções, remove linhas vazias e comentários
    local -a EXCECOES
    mapfile -t EXCECOES < <(grep -vE '^\s*(#|$)' "$ARQ_EXCECOES")

    # Constrói regex ancorada (evita match parcial: "apt" não casa "apt-utils")
    local PADRAO
    PADRAO="^($(IFS='|'; echo "${EXCECOES[*]}"))$"

    dpkg --get-selections | grep -v deinstall | awk '{print $1}' \
        | grep -Ev "$PADRAO"

    echo ""
}

# ----- Lista 2: Pacotes APT do sistema (essenciais/base) -----
lista_2() {
    echo ""
    echo "=== [2] Pacotes APT do sistema (base/essenciais) ==="
    echo ""
    dpkg-query -W -f='${Package} ${Priority}\n' 2>/dev/null \
        | awk '$2=="required" || $2=="important" {print $1}'
    echo ""
}

# ----- Lista 3: Pacotes instalados manualmente -----
lista_3() {
    echo ""
    echo "=== [3] Pacotes instalados manualmente ==="
    echo ""
    apt-mark showmanual
    echo ""
}

# ----- Lista 4: Pacotes atualizáveis -----
lista_4() {
    echo ""
    echo "=== [4] Pacotes com atualização disponível ==="
    echo ""
    apt list --upgradable 2>/dev/null
    echo ""
}

# ----- Lista 5: Snaps instalados -----
lista_5() {
    echo ""
    echo "=== [5] Snaps instalados ==="
    echo ""
    if command -v snap >/dev/null 2>&1; then
        snap list
    else
        echo "snap não está instalado neste sistema."
    fi
    echo ""
}

# ----- Lista 6: Serviços systemd ativos -----
lista_6() {
    echo ""
    echo "=== [6] Serviços systemd ativos ==="
    echo ""
    systemctl list-units --type=service --state=running --no-pager
    echo ""
}

# ----- Lista 7: Serviços systemd com falha -----
lista_7() {
    echo ""
    echo "=== [7] Serviços systemd com falha ==="
    echo ""
    systemctl list-units --type=service --state=failed --no-pager
    echo ""
}

# ----- Lista 8: Discos e uso de espaço -----
lista_8() {
    echo ""
    echo "=== [8] Discos e uso de espaço ==="
    echo ""
    df -h
    echo ""
}

# ----- Lista 9: Usuários do sistema (shell válido) -----
lista_9() {
    echo ""
    echo "=== [9] Usuários com shell válido ==="
    echo ""
    awk -F: '$7 !~ /(nologin|false)$/ {printf "%-20s UID:%s  Shell:%s\n", $1, $3, $7}' /etc/passwd
    echo ""
}

# ----- Lista 10: Portas em escuta -----
lista_10() {
    echo ""
    echo "=== [10] Portas em escuta (LISTEN) ==="
    echo ""
    if command -v ss >/dev/null 2>&1; then
        ss -tulnp 2>/dev/null
    else
        netstat -tulnp 2>/dev/null
    fi
    echo ""
}

# ----- Menu -----
menu() {
    clear
    echo "==============================================="
    echo "            MENU DE LISTAS (10 opções)         "
    echo "==============================================="
    echo " [1]  Pacotes APT instalados (sem os do sistema)"
    echo " [2]  Pacotes APT do sistema (base/essenciais)"
    echo " [3]  Pacotes instalados manualmente"
    echo " [4]  Pacotes com atualização disponível"
    echo " [5]  Snaps instalados"
    echo " [6]  Serviços systemd ativos"
    echo " [7]  Serviços systemd com falha"
    echo " [8]  Discos e uso de espaço"
    echo " [9]  Usuários com shell válido"
    echo " [10] Portas em escuta (LISTEN)"
    echo " [0]  Sair"
    echo "==============================================="
    echo -n "Escolha uma opção: "
}

# ----- Loop principal -----
while true; do
    menu
    read -r opcao

    case "$opcao" in
        1)  lista_1 ;;
        2)  lista_2 ;;
        3)  lista_3 ;;
        4)  lista_4 ;;
        5)  lista_5 ;;
        6)  lista_6 ;;
        7)  lista_7 ;;
        8)  lista_8 ;;
        9)  lista_9 ;;
        10) lista_10 ;;
        0)
            echo "Saindo..."
            exit 0
            ;;
        *)
            echo ""
            echo "⚠️  Opção inválida! Tente novamente."
            ;;
    esac

    echo -n "Pressione ENTER para voltar ao menu..."
    read -r
done