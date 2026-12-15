#!/bin/bash

# ==========================================
# Instalador Firefox - Kubuntu
# Menu de seleção de arquivos Tarball
# ==========================================

set -e

DESTINO="/opt/firefox"
BINARIO="/usr/local/bin/firefox"
ATALHO="/usr/local/share/applications/firefox.desktop"

PASTA="$HOME/Downloads/files"

echo "======================================"
echo "       FIREFOX - INSTALADOR"
echo "======================================"
echo
echo "Selecione o arquivo Firefox:"
echo

# Localizar arquivos compactados
mapfile -d '' ARQUIVOS < <(
    find "$PASTA" -maxdepth 1 -type f \
    \( -name "*.tar.gz" -o -name "*.tgz" \
    -o -name "*.tar.bz2" -o -name "*.tbz2" \
    -o -name "*.tar.xz" \) -print0 | sort -z
)

if [ ${#ARQUIVOS[@]} -eq 0 ]; then
    echo "Nenhum arquivo Firefox encontrado em:"
    echo "$PASTA"
    exit 1
fi

# Exibir menu
for i in "${!ARQUIVOS[@]}"; do
    echo "$((i+1))) $(basename "${ARQUIVOS[$i]}")"
done

echo
echo "0) Sair"
echo

read -rp "Digite sua opção: " OPCAO

if [[ ! "$OPCAO" =~ ^[0-9]+$ ]]; then
    echo "Opção inválida."
    exit 1
fi

if [ "$OPCAO" -eq 0 ]; then
    echo "Instalação cancelada."
    exit 0
fi

if [ "$OPCAO" -lt 1 ] || [ "$OPCAO" -gt "${#ARQUIVOS[@]}" ]; then
    echo "Opção inexistente."
    exit 1
fi

ARQUIVO="${ARQUIVOS[$((OPCAO-1))]}"

echo
echo "Arquivo selecionado:"
echo "$(basename "$ARQUIVO")"
echo

# Confirmar instalação
read -rp "Deseja instalar? (s/n): " CONFIRMA

if [[ ! "$CONFIRMA" =~ ^[sS]$ ]]; then
    echo "Instalação cancelada."
    exit 0
fi

TEMP=$(mktemp -d)
trap 'rm -rf "$TEMP"' EXIT

echo
echo "[1/4] Extraindo Firefox..."

tar -xf "$ARQUIVO" -C "$TEMP"

if [ ! -x "$TEMP/firefox/firefox" ]; then
    echo "Erro: estrutura do Firefox não encontrada."
    exit 1
fi

echo "[2/4] Instalando em /opt..."

sudo mkdir -p /opt
sudo rm -rf "$DESTINO"
sudo cp -a "$TEMP/firefox" "$DESTINO"

echo "[3/4] Criando comando global..."

sudo ln -sfn "$DESTINO/firefox" "$BINARIO"

echo "[4/4] Criando atalho KDE..."

sudo mkdir -p "$(dirname "$ATALHO")"

sudo tee "$ATALHO" > /dev/null <<EOF
[Desktop Entry]
Name=Firefox
Comment=Navegador Firefox
Exec=/opt/firefox/firefox %u
Icon=/opt/firefox/browser/chrome/icons/default/default128.png
Terminal=false
Type=Application
Categories=Network;WebBrowser;
StartupNotify=true
EOF

echo
echo "======================================"
echo " Firefox instalado com sucesso!"
echo "======================================"
echo
echo "Local: $DESTINO"
echo "Comando: firefox"
