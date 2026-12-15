#!/bin/bash
sudo ls
# Verifica se o script está sendo executado como root
if [ "$EUID" -ne 0 ]; then
  echo "Por favor, execute este script como root (use sudo)."
  exit 1
fi

# Função para listar os serviços
listar_servicos() {
    echo "--- Listando todos os serviços (Unit Files) ---"
    # Lista todos os arquivos de serviço e seus estados (enabled/disabled)
    sudo systemctl list-unit-files --type=service --no-pager
    echo "----------------------------------------------"
}

# Função para ativar ou desativar
gerenciar_servico() {
    local SERVICO=$1
    local ACAO=$2

    # Verifica se o serviço existe
    if ! systemctl list-unit-files --type=service | grep -q "^$SERVICO.service"; then
        echo "Erro: O serviço '$SERVICO' não foi encontrado."
        return 1
    fi

    case $ACAO in
        1)
            echo "Ativando e iniciando o serviço: $SERVICO"
            # Habilita para iniciar no boot e inicia agora
            systemctl enable --now "$SERVICO.service"
            ;;
        2)
            echo "Desativando e parando o serviço: $SERVICO"
            # Desabilita do boot e para agora
            systemctl disable --now "$SERVICO.service"
            ;;
        *)
            echo "Opção inválida."
            return 1
            ;;
    esac

    # Mostra o status após a ação
    echo "--- Status atual de $SERVICO ---"
    systemctl status "$SERVICO.service" --no-pager -l
}

# Loop principal
while true; do
    echo ""
    echo "=== Gerenciador de Serviços Systemd ==="
    echo "1) Listar serviços"
    echo "2) Escolher e Ativar/Desativar serviço"
    echo "3) Sair"
    read -p "Escolha uma opção [1-3]: " OPCAO

    case $OPCAO in
        1)
            listar_servicos
            ;;
        2)
            read -p "Digite o nome do serviço (ex: nginx, ssh, cron): " NOME_SERVICO
            # Remove a extensão .service se o usuário digitou
            NOME_SERVICO=${NOME_SERVICO%.service}

            echo "O que deseja fazer com '$NOME_SERVICO'?"
            echo "1) Ativar (Enable + Start)"
            echo "2) Desativar (Disable + Stop)"
            read -p "Escolha [1-2]: " ACAO_SERVICO

            gerenciar_servico "$NOME_SERVICO" "$ACAO_SERVICO"
            ;;
        3)
            echo "Saindo..."
            exit 0
            ;;
        *)
            echo "Opção inválida."
            ;;
    esac
done
