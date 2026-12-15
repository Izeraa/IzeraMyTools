#!/bin/bash
#
# ccclean.sh - Limpeza geral do Linux (APT, Flatpak, caches de navegadores)
#

# Não remova arquivos de lock do APT/dpkg manualmente.
# Isso pode corromper o banco de pacotes se outra instalação estiver em andamento.

set -u

GREEN='\033[0;32m'; YELLOW='\033[1;33m'; RED='\033[0;31m'; RESET='\033[0m'
log()  { echo -e "${GREEN}[LIMPEZA]${RESET} $1"; }
warn() { echo -e "${YELLOW}[AVISO]${RESET} $1"; }
err()  { echo -e "${RED}[ERRO]${RESET} $1"; }
have() { command -v "$1" >/dev/null 2>&1; }

echo "======================================"
echo "       LIMPEZA GERAL DO LINUX"
echo "======================================"
echo "Usuário: $USER"
echo "Home:    $HOME"
echo
read -rp "Deseja iniciar a limpeza? (s/N): " CONFIRM
[[ "$CONFIRM" =~ ^[Ss]$ ]] || { echo "Cancelado."; exit 0; }

# --------------------------------------------
# 1. TEMPORÁRIOS DO SISTEMA
# --------------------------------------------
log "Limpando temporários do sistema..."
sudo find /tmp -mindepth 1 -maxdepth 1 -mtime +2 -exec rm -rf -- {} + 2>/dev/null
sudo find /var/tmp -mindepth 1 -maxdepth 1 -mtime +7 -exec rm -rf -- {} + 2>/dev/null

# --------------------------------------------
# 2. CACHE DO USUÁRIO (HOME)
# --------------------------------------------
log "Limpando cache do HOME..."
[[ -d "$HOME/.cache" ]] && find "$HOME/.cache" -mindepth 1 -maxdepth 1 -exec rm -rf -- {} + 2>/dev/null
rm -rf "$HOME/.thumbnails"/* 2>/dev/null
rm -rf "$HOME/.cache/thumbnails"/* 2>/dev/null

# --------------------------------------------
# 3. LIXEIRA
# --------------------------------------------
log "Esvaziando lixeira..."
if [[ -d "$HOME/.local/share/Trash" ]]; then
    rm -rf "$HOME/.local/share/Trash/files/"* 2>/dev/null
    rm -rf "$HOME/.local/share/Trash/info/"*  2>/dev/null
fi

# --------------------------------------------
# 4. FLATPAK
# --------------------------------------------
if have flatpak; then
    log "Limpando Flatpak (runtimes e aplicativos não usados)..."
    flatpak uninstall --unused -y >/dev/null 2>&1 || warn "Nenhum runtime Flatpak não usado."

    # Remove o arquivo/diretório oculto .remove, caso exista.
    # Local mais comum: ~/.local/share/flatpak/.remove
    for remove_path in \
        "$HOME/.local/share/flatpak/.remove" \
        "$HOME/.var/app/.remove" \
        "/var/lib/flatpak/.remove"; do
        if [[ -e "$remove_path" || -L "$remove_path" ]]; then
            log "Removendo: $remove_path"
            if [[ "$remove_path" == /var/* ]]; then
                sudo rm -rf -- "$remove_path" 2>/dev/null || warn "Não foi possível remover $remove_path"
            else
                rm -rf -- "$remove_path" 2>/dev/null || warn "Não foi possível remover $remove_path"
            fi
        fi
    done

    # Cache geral do Flatpak e caches individuais dos aplicativos.
    for cache_path in \
        "$HOME/.cache/flatpak" \
        "$HOME/.local/share/flatpak/repo/tmp"; do
        if [[ -d "$cache_path" ]]; then
            log "Limpando cache: $cache_path"
            find "$cache_path" -mindepth 1 -delete 2>/dev/null
        fi
    done

    if [[ -d "$HOME/.var/app" ]]; then
        log "Limpando caches dos aplicativos Flatpak..."
        find "$HOME/.var/app" -type d -name cache -prune -exec rm -rf -- {} + 2>/dev/null
    fi
else
    warn "Flatpak não encontrado."
fi

# --------------------------------------------
# 5. GOOGLE CHROME (APT)
# --------------------------------------------
if dpkg -l 2>/dev/null | grep -q '^ii  google-chrome-stable'; then
    log "Chrome (APT) detectado — limpando cache..."
    rm -rf "$HOME/.cache/google-chrome"/* 2>/dev/null
    for v in google-chrome google-chrome-beta google-chrome-unstable; do
        [[ -d "$HOME/.config/$v" ]] || continue
        find "$HOME/.config/$v" -type d \( -name GPUCache -o -name ShaderCache -o -name 'Code Cache' \) \
            -prune -exec rm -rf -- {} + 2>/dev/null
    done
else
    warn "Google Chrome (APT) não encontrado."
fi

# --------------------------------------------
# 6. FIREFOX (APT / SNAP / FLATPAK)
# --------------------------------------------
FIREFOX_FOUND=0

if dpkg -l 2>/dev/null | grep -Eq '^ii  (firefox|firefox-esr)\b'; then
    FIREFOX_FOUND=1
    log "Firefox (APT) — limpando cache..."
    rm -rf "$HOME/.cache/mozilla/firefox/"* 2>/dev/null
    [[ -d "$HOME/.mozilla/firefox" ]] && find "$HOME/.mozilla/firefox" -type d \
        \( -name cache2 -o -name startupCache -o -name shader-cache -o -name thumbnails -o -name OfflineCache \) \
        -prune -exec rm -rf -- {} + 2>/dev/null
fi

if have snap && snap list 2>/dev/null | awk '{print $1}' | grep -qx firefox; then
    FIREFOX_FOUND=1
    log "Firefox (Snap) — limpando cache..."
    rm -rf "$HOME/snap/firefox/common/.cache/mozilla/firefox/"* 2>/dev/null
    [[ -d "$HOME/snap/firefox/common/.mozilla/firefox" ]] && find "$HOME/snap/firefox/common/.mozilla/firefox" -type d \
        \( -name cache2 -o -name startupCache -o -name shader-cache -o -name thumbnails -o -name OfflineCache \) \
        -prune -exec rm -rf -- {} + 2>/dev/null
fi

if have flatpak && flatpak list --app 2>/dev/null | grep -q 'org.mozilla.firefox'; then
    FIREFOX_FOUND=1
    log "Firefox (Flatpak) — limpando cache..."
    rm -rf "$HOME/.var/app/org.mozilla.firefox/cache/"* 2>/dev/null
    [[ -d "$HOME/.var/app/org.mozilla.firefox/.mozilla/firefox" ]] && find "$HOME/.var/app/org.mozilla.firefox/.mozilla/firefox" -type d \
        \( -name cache2 -o -name startupCache -o -name shader-cache -o -name thumbnails -o -name OfflineCache \) \
        -prune -exec rm -rf -- {} + 2>/dev/null
fi

[[ $FIREFOX_FOUND -eq 0 ]] && warn "Firefox não encontrado."

# --------------------------------------------
# 7. APT — CACHE E PACOTES NÃO UTILIZADOS
# --------------------------------------------
if have apt-get; then
    log "Limpando todo o cache de pacotes do APT..."
    sudo apt-get clean

    log "Removendo pacotes antigos/obsoletos do cache do APT..."
    sudo apt-get autoclean -y

    log "Removendo dependências que não são mais necessárias..."
    sudo apt-get autoremove --purge -y

    log "Limpeza do APT concluída!"
else
    warn "APT não encontrado."
fi

# --------------------------------------------
# 8. JOURNAL
# --------------------------------------------
if have journalctl; then
    log "Limpando logs antigos do journal (7 dias)..."
    sudo journalctl --vacuum-time=7d
fi

# ============================================
# NOVAS LIMPEZAS FORA DO HOME (系统级)
# ============================================

# --------------------------------------------
# 9. SNAP — REMOVER REVISÕES ANTIGAS (fora do home)
# --------------------------------------------
if have snap; then
    log "Limpando revisões antigas do Snap..."

    # Lista revisões desabilitadas (disabled) e remove uma a uma
    snap list --all 2>/dev/null | awk '/disabled/{print $1, $3}' | \
    while read -r name rev; do
        [ -n "$name" ] && [ -n "$rev" ] || continue
        log "  Removendo $name (revision $rev)..."
        sudo snap remove "$name" --revision="$rev" >/dev/null 2>&1 || \
            warn "  Falha ao remover $name rev $rev"
    done

    # Cache do snapd (arquivos .snap baixados que não estão em uso)
    if [ -d /var/lib/snapd/cache ]; then
        log "Limpando cache de downloads do snapd..."
        sudo find /var/lib/snapd/cache -type f -mtime +7 -delete 2>/dev/null
    fi
else
    warn "Snap não encontrado."
fi

# --------------------------------------------
# 10. PHP — ARQUIVOS DE UPLOAD TEMPORÁRIOS (se existirem)
# --------------------------------------------
if [ -d /var/lib/php/uploads ]; then
    log "Limpando uploads temporários do PHP (arquivos com +1h)..."
    sudo find /var/lib/php/uploads -type f -mmin +60 -delete 2>/dev/null
else
    warn "Diretório /var/lib/php/uploads não existe (PHP não instalado ou config diferente)."
fi

# --------------------------------------------
# 11. LOGS ANTIGOS EM /var/log (APENAS .gz e .old — NÃO toca nos ativos)
# --------------------------------------------
log "Limpando arquivos de log comprimidos/antigos em /var/log..."
sudo find /var/log -type f \( -name "*.gz" -o -name "*.old" -o -name "*.1" \) -mtime +30 -delete 2>/dev/null || \
    warn "Nada antigo para remover em /var/log ou permissão negada."

# --------------------------------------------
# 12. FINALIZAÇÃO
# --------------------------------------------
echo
echo "======================================"
echo -e "${GREEN}LIMPEZA CONCLUÍDA!${RESET}"
echo "======================================"
echo "Espaço disponível em $HOME:"
df -h "$HOME"
echo
log "Recomenda-se reiniciar o sistema."