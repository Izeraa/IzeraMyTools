use std::{
    env,
    io::{self, Write},
    path::PathBuf,
    process::{Command, Output},
    sync::OnceLock,
    thread,
    time::Duration,
};

const PROTECTED_NAMES: &[&str] = &[
    ".env",
    ".env.local",
    ".env.production",
    "secrets",
    "credentials",
    "id_rsa",
    "id_ed25519",
];

const PROTECTED_EXTENSIONS: &[&str] = &[
    "sqlite", "sqlite3", "db", "db3",
    "pem", "key", "p12", "pfx", "kdbx",
];

#[derive(Debug)]
struct Change {
    status: String,
    path: String,
}

fn git(dir: &PathBuf, args: &[&str]) -> Result<Output, String> {
    Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("LC_MESSAGES", "C")
        .output()
        .map_err(|e| format!("Não foi possível executar Git: {e}"))
}

fn git_ok(dir: &PathBuf, args: &[&str]) -> Result<String, String> {
    let output = git(dir, args)?;

    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).to_string());
    }

    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

// ---------------------------------------------------------------------------
// GitHub: autenticação via gh, tentativas automáticas e diagnóstico de erros
// ---------------------------------------------------------------------------

fn gh_available() -> bool {
    static AVAILABLE: OnceLock<bool> = OnceLock::new();
    *AVAILABLE.get_or_init(|| {
        Command::new("gh")
            .arg("--version")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    })
}

fn auth_args() -> Vec<String> {
    if !gh_available() {
        return Vec::new();
    }
    vec![
        "-c".into(),
        "credential.https://github.com.helper=".into(),
        "-c".into(),
        "credential.https://github.com.helper=!gh auth git-credential".into(),
    ]
}

fn diagnose(stderr: &str) -> (&'static str, bool) {
    let lower = stderr.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| lower.contains(w));

    if has(&[
        "could not read username",
        "authentication failed",
        "invalid username or password",
        "terminal prompts disabled",
        "gh auth login",
        "bad credentials",
    ]) {
        ("Autenticação falhou. Use a opção 2 do menu ou rode `gh auth login`.", false)
    } else if has(&["permission denied", "publickey"]) {
        ("Chave SSH recusada. Use a URL HTTPS ou configure sua chave SSH no GitHub.", false)
    } else if has(&["non-fast-forward", "rejected", "fetch first"]) {
        ("O GitHub tem commits que você não tem localmente (push rejeitado).", false)
    } else if has(&["repository not found", "not found", "write access"]) {
        ("Repositório não encontrado ou sem permissão de escrita para esta conta.", false)
    } else if has(&[
        "could not resolve host",
        "timed out",
        "connection",
        "rpc failed",
        "early eof",
        "http2",
        "http/2",
        "ssl",
        "gnutls",
        "unexpected disconnect",
        "502",
        "503",
    ]) {
        ("Falha de rede com o GitHub (internet, VPN ou proxy).", true)
    } else {
        ("", true)
    }
}

fn git_network(dir: &PathBuf, args: &[&str]) -> Result<Output, String> {
    let mut last_error = String::new();

    for attempt in 1..=3u64 {
        let mut full: Vec<String> = auth_args();
        if attempt >= 2 {
            full.push("-c".into());
            full.push("http.version=HTTP/1.1".into());
        }
        full.extend(args.iter().map(|a| a.to_string()));
        let refs: Vec<&str> = full.iter().map(String::as_str).collect();

        let output = git(dir, &refs)?;
        if output.status.success() {
            return Ok(output);
        }

        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let (hint, retryable) = diagnose(&stderr);
        last_error = if hint.is_empty() {
            stderr
        } else {
            format!("{stderr}\n💡 {hint}")
        };

        if !retryable || attempt == 3 {
            break;
        }
        println!("⚠️ Falha ao falar com o GitHub (tentativa {attempt}/3). Tentando de novo em {}s...", attempt * 2);
        thread::sleep(Duration::from_secs(attempt * 2));
    }

    Err(last_error)
}

// Opção 1: consultar ou instalar git e gh no Linux
fn check_or_install_tools() -> Result<(), String> {
    println!("\n🔍 VERIFICANDO FERRAMENTAS (GIT E GH)\n");

    let git_installed = Command::new("git")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);

    let gh_installed = Command::new("gh")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);

    if git_installed {
        if let Ok(out) = Command::new("git").arg("--version").output() {
            println!("✅ Git encontrado: {}", String::from_utf8_lossy(&out.stdout).trim());
        }
    } else {
        println!("❌ Git não encontrado.");
    }

    if gh_installed {
        if let Ok(out) = Command::new("gh").arg("--version").output() {
            println!("✅ GitHub CLI (gh) encontrado: {}", String::from_utf8_lossy(&out.stdout).trim());
        }
    } else {
        println!("❌ GitHub CLI (gh) não encontrado.");
    }

    if git_installed && gh_installed {
        println!("✅ Tudo pronto! Git e gh já estão instalados.");
        return Ok(());
    }

    if !ask("Deseja instalar os pacotes ausentes agora via gerenciador do sistema?") {
        println!("Instalação cancelada.");
        return Ok(());
    }

    if Command::new("apt-get").arg("--version").output().is_ok_and(|o| o.status.success()) {
        let mut pkgs: Vec<&str> = Vec::new();
        if !git_installed { pkgs.push("git"); }
        if !gh_installed { pkgs.push("gh"); }

        let update_status = Command::new("sudo")
            .args(["apt-get", "update"])
            .status()
            .map_err(|e| format!("Falha ao rodar apt-get update: {e}"))?;
        if !update_status.success() {
            return Err("Falha ao atualizar lista de pacotes com apt-get update.".into());
        }

        let mut args = vec!["apt-get", "install", "-y"];
        args.extend(pkgs);
        let install_status = Command::new("sudo")
            .args(&args)
            .status()
            .map_err(|e| format!("Falha ao instalar pacotes com apt-get: {e}"))?;
        if !install_status.success() {
            return Err("A instalação via apt-get retornou erro.".into());
        }
    } else if Command::new("dnf").arg("--version").output().is_ok_and(|o| o.status.success()) {
        let mut args = vec!["dnf", "install", "-y"];
        if !git_installed { args.push("git"); }
        if !gh_installed { args.push("gh"); }
        let install_status = Command::new("sudo")
            .args(&args)
            .status()
            .map_err(|e| format!("Falha ao instalar pacotes com dnf: {e}"))?;
        if !install_status.success() {
            return Err("A instalação via dnf retornou erro.".into());
        }
    } else if Command::new("pacman").arg("--version").output().is_ok_and(|o| o.status.success()) {
        let mut args = vec!["pacman", "-S", "--noconfirm"];
        if !git_installed { args.push("git"); }
        if !gh_installed { args.push("github-cli"); }
        let install_status = Command::new("sudo")
            .args(&args)
            .status()
            .map_err(|e| format!("Falha ao instalar pacotes com pacman: {e}"))?;
        if !install_status.success() {
            return Err("A instalação via pacman retornou erro.".into());
        }
    } else {
        return Err("Gerenciador de pacotes não reconhecido automaticamente. Instale 'git' e 'gh' manualmente.".into());
    }

    println!("✅ Instalação concluída!");
    Ok(())
}

// Opção 2: verificar ou gerenciar autenticação da conta no gh
fn check_or_auth_gh() -> Result<(), String> {
    println!("\n🔐 STATUS DA AUTENTICAÇÃO DO GITHUB CLI (gh)\n");

    let gh_present = Command::new("gh")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);

    if !gh_present {
        return Err("GitHub CLI (gh) não encontrado. Use a opção 1 para instalar.".into());
    }

    let status_out = Command::new("gh")
        .args(["auth", "status"])
        .output()
        .map_err(|e| format!("Falha ao consultar `gh auth status`: {e}"))?;

    if status_out.status.success() {
        let out = String::from_utf8_lossy(&status_out.stdout);
        let err = String::from_utf8_lossy(&status_out.stderr);
        if !out.trim().is_empty() {
            println!("{}", out.trim());
        }
        if !err.trim().is_empty() {
            println!("{}", err.trim());
        }
        println!("✅ Você já está autenticado no GitHub!");

        if ask("Deseja atualizar/refazer a autenticação mesmo assim (`gh auth refresh`)?") {
            let refresh = Command::new("gh")
                .args(["auth", "refresh"])
                .status()
                .map_err(|e| format!("Falha ao executar `gh auth refresh`: {e}"))?;
            if !refresh.success() {
                return Err("Falha ao atualizar autenticação.".into());
            }
            println!("✅ Autenticação atualizada!");
        }
        return Ok(());
    }

    println!("⚠️ Nenhuma sessão ativa encontrada no `gh`.");
    if ask("Conectar sua conta do GitHub agora (`gh auth login`)?") {
        let login = Command::new("gh")
            .args(["auth", "login"])
            .status()
            .map_err(|e| format!("Falha ao executar `gh auth login`: {e}"))?;
        if !login.success() {
            return Err("O login no `gh` não foi concluído.".into());
        }
        println!("✅ Conta conectada com sucesso!");
    } else {
        println!("Operação cancelada.");
    }

    Ok(())
}

fn valid_github_repo_name(name: &str) -> bool {
    let parts: Vec<&str> = name.split('/').collect();
    if parts.is_empty() || parts.len() > 2 {
        return false;
    }

    parts.iter().all(|part| {
        !part.is_empty()
            && *part != "."
            && *part != ".."
            && part
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.'))
    })
}

fn create_github_repo(selected: &mut Option<PathBuf>) -> Result<(), String> {
    if !gh_available() {
        return Err("GitHub CLI (gh) não encontrado. Use a opção 1 para instalar.".into());
    }

    let auth = Command::new("gh")
        .args(["auth", "status"])
        .output()
        .map_err(|e| format!("Falha ao verificar autenticação do GitHub CLI: {e}"))?;
    if !auth.status.success() {
        return Err("Você não está autenticado. Use a opção 2 para conectar sua conta GitHub.".into());
    }

    let dir = match selected.clone() {
        Some(dir) => dir,
        None => {
            let input = read_line("Pasta local a enviar (Enter = pasta atual): ")?;
            let path = if input.is_empty() {
                env::current_dir()
                    .map_err(|e| format!("Não foi possível obter o diretório atual: {e}"))?
            } else {
                PathBuf::from(input)
            };
            let folder = path
                .canonicalize()
                .map_err(|e| format!("Diretório inválido: {e}"))?;

            match resolve_repository(&folder.to_string_lossy()) {
                Ok(root) => {
                    if root != folder && !ask(&format!(
                        "Esta pasta pertence ao repositório em {}. Usar o repositório inteiro?",
                        root.display()
                    )) {
                        println!("Operação cancelada.");
                        return Ok(());
                    }
                    root
                }
                Err(_) => {
                    if !ask(&format!(
                        "{} ainda não é um repositório Git. Inicializar aqui?",
                        folder.display()
                    )) {
                        println!("Operação cancelada.");
                        return Ok(());
                    }
                    git_ok(&folder, &["init"])?;
                    git_ok(&folder, &["symbolic-ref", "HEAD", "refs/heads/main"])?;
                    folder
                }
            }
        }
    };

    if git(&dir, &["remote", "get-url", "origin"])?.status.success() {
        return Err(
            "Este repositório já possui um 'origin'. Use a opção 4 para conectá-lo ou a opção 8 para desvinculá-lo antes de criar outro."
                .into(),
        );
    }

    let name = read_line("Nome do novo repositório (repo ou owner/repo): ")?;
    if !valid_github_repo_name(&name) {
        return Err("Nome inválido. Use repo ou owner/repo, sem espaços.".into());
    }

    println!("Visibilidade do repositório:");
    println!("1: Público");
    println!("2: Privado");
    let visibility = match read_line("Escolha 1 ou 2: ")?.as_str() {
        "1" => "--public",
        "2" => "--private",
        _ => return Err("Escolha inválida. Nada foi criado.".into()),
    };

    println!("\nCriando {name} no GitHub...");
    let output = Command::new("gh")
        .args(["repo", "create", &name, visibility, "--source"])
        .arg(&dir)
        .args(["--remote", "origin"])
        .output()
        .map_err(|e| format!("Não foi possível executar `gh repo create`: {e}"))?;

    if !output.status.success() {
        return Err(format!(
            "Falha ao criar o repositório no GitHub:\n{}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }

    let message = String::from_utf8_lossy(&output.stdout);
    if !message.trim().is_empty() {
        println!("{}", message.trim());
    }
    println!("✅ Repositório criado e conectado como origin.");
    *selected = Some(dir.clone());
    push_changes(&dir)
}

struct RemoteRepo {
    name: String,
    private: bool,
}

fn list_github_repos() -> Result<Vec<RemoteRepo>, String> {
    if !gh_available() {
        return Err("GitHub CLI (gh) não encontrado. Use a opção 1 para instalar.".into());
    }

    let mut last_error = String::new();
    for attempt in 1..=3u64 {
        let output = Command::new("gh")
            .args([
                "repo",
                "list",
                "--limit",
                "200",
                "--json",
                "nameWithOwner,isPrivate",
                "--jq",
                r#".[] | "\(.nameWithOwner)\t\(.isPrivate)""#,
            ])
            .output()
            .map_err(|e| format!("Não foi possível executar gh: {e}"))?;

        if output.status.success() {
            let text = String::from_utf8_lossy(&output.stdout).to_string();
            let repos = text
                .lines()
                .filter_map(|line| {
                    let mut parts = line.split('\t');
                    let name = parts.next()?.trim();
                    let private = parts.next()?.trim() == "true";
                    if name.is_empty() {
                        None
                    } else {
                        Some(RemoteRepo { name: name.to_string(), private })
                    }
                })
                .collect();
            return Ok(repos);
        }

        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let (hint, retryable) = diagnose(&stderr);
        last_error = if hint.is_empty() { stderr } else { format!("{stderr}\n💡 {hint}") };
        if !retryable || attempt == 3 {
            break;
        }
        println!("⚠️ Falha ao listar repositórios (tentativa {attempt}/3). Tentando de novo...");
        thread::sleep(Duration::from_secs(attempt * 2));
    }

    Err(format!("Não foi possível listar seus repositórios:\n{last_error}"))
}

fn choose_github_repo() -> Result<Option<String>, String> {
    println!("\n🔎 Buscando seus repositórios no GitHub...");
    let repos = list_github_repos()?;
    if repos.is_empty() {
        println!("Nenhum repositório encontrado. Você ainda pode digitar owner/repo.");
    }

    let mut filter = String::new();
    loop {
        let visible: Vec<usize> = repos
            .iter()
            .enumerate()
            .filter(|(_, r)| filter.is_empty() || r.name.to_lowercase().contains(&filter))
            .map(|(i, _)| i)
            .collect();

        if filter.is_empty() {
            println!("\n☁️ SEUS REPOSITÓRIOS:");
        } else {
            println!("\n☁️ SEUS REPOSITÓRIOS (filtro: {filter}):");
        }
        for (n, &i) in visible.iter().enumerate() {
            let repo = &repos[i];
            let lock = if repo.private { " 🔒" } else { "" };
            println!("  [{}] {}{}", n + 1, repo.name, lock);
        }
        if visible.is_empty() {
            println!("  (nenhum encontrado)");
        }

        let input = read_line("Número, texto p/ filtrar, owner/repo, Enter p/ limpar filtro ou 0 p/ cancelar: ")?;
        if input == "0" {
            return Ok(None);
        }
        if input.is_empty() {
            filter.clear();
            continue;
        }
        if let Ok(number) = input.parse::<usize>() {
            if number >= 1 && number <= visible.len() {
                return Ok(Some(repos[visible[number - 1]].name.clone()));
            }
            println!("❌ Número fora da lista.");
            continue;
        }
        if input.contains('/') && !input.contains(' ') {
            return Ok(Some(input));
        }
        filter = input.to_lowercase();
    }
}

fn slug_from_url(url: &str) -> String {
    let trimmed = url.trim().trim_end_matches('/');
    let trimmed = trimmed.strip_suffix(".git").unwrap_or(trimmed);
    let parts: Vec<&str> = trimmed.rsplit(|c: char| c == '/' || c == ':').take(2).collect();
    if parts.len() == 2 {
        format!("{}/{}", parts[1], parts[0]).to_lowercase()
    } else {
        trimmed.to_lowercase()
    }
}

fn remote_default_branch(dir: &PathBuf) -> Option<String> {
    let output = git_network(dir, &["ls-remote", "--symref", "origin", "HEAD"]).ok()?;
    let text = String::from_utf8_lossy(&output.stdout).to_string();
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("ref: refs/heads/") {
            let branch = rest.split_whitespace().next()?;
            return Some(branch.to_string());
        }
    }
    None
}

fn connect_to_github(selected: &mut Option<PathBuf>) -> Result<(), String> {
    let input = read_line("Pasta LOCAL a enviar (Enter = pasta atual / $(pwd)): ")?;
    let raw = if input.is_empty() {
        env::current_dir().map_err(|e| format!("Não foi possível obter o diretório atual: {e}"))?
    } else {
        PathBuf::from(&input)
    };
    let folder = raw
        .canonicalize()
        .map_err(|e| format!("Diretório inválido: {e}"))?;

    let repo_name = match choose_github_repo()? {
        Some(name) => name,
        None => {
            println!("Cancelado.");
            return Ok(());
        }
    };
    let url = format!("https://github.com/{repo_name}.git");

    let root = match resolve_repository(&folder.to_string_lossy()) {
        Ok(root) => {
            if root != folder {
                println!("ℹ️ Esta pasta faz parte do repositório Git em: {}", root.display());
                if !ask("Usar esse repositório (ele será enviado por inteiro)?") {
                    println!("Cancelado.");
                    return Ok(());
                }
            }
            root
        }
        Err(_) => {
            println!("ℹ️ A pasta {} ainda não é um repositório Git.", folder.display());
            if !ask("Inicializar um repositório Git nesta pasta?") {
                println!("Cancelado.");
                return Ok(());
            }
            git_ok(&folder, &["init"])?;
            git_ok(&folder, &["symbolic-ref", "HEAD", "refs/heads/main"])?;
            folder.clone()
        }
    };

    match git_ok(&root, &["remote", "get-url", "origin"]) {
        Ok(current) => {
            if slug_from_url(&current) != repo_name.to_lowercase() {
                println!("⚠️ O 'origin' atual aponta para: {current}");
                println!("   Destino escolhido:             {url}");
                if !ask("Trocar o origin para o destino escolhido?") {
                    println!("Cancelado.");
                    return Ok(());
                }
                git_ok(&root, &["remote", "set-url", "origin", &url])?;
            }
        }
        Err(_) => {
            git_ok(&root, &["remote", "add", "origin", &url])?;
        }
    }

    println!("⬇️ Consultando {repo_name} no GitHub...");
    fetch_remote(&root)?;

    let has_commits = git(&root, &["rev-parse", "--verify", "--quiet", "HEAD"])?
        .status
        .success();
    if !has_commits {
        if let Some(branch) = remote_default_branch(&root) {
            if remote_branch_exists(&root, &branch)? {
                let remote_ref = format!("origin/{branch}");
                let count = git_ok(&root, &["rev-list", "--count", &remote_ref])?;
                println!("\n⚠️ {repo_name} já tem conteúdo (branch {branch}, {count} commits).");
                println!("   O histórico local será alinhado com o do GitHub; seus arquivos não são alterados.");
                println!("   Arquivos que existem no GitHub e não existem nesta pasta aparecerão como REMOVIDO.");
                if !ask("Continuar?") {
                    println!("Cancelado.");
                    return Ok(());
                }
                let head_ref = format!("refs/heads/{branch}");
                git_ok(&root, &["symbolic-ref", "HEAD", &head_ref])?;
                git_ok(&root, &["reset", "--mixed", &remote_ref])?;
            }
        }
    }

    println!("✅ {} conectada a {repo_name}.", root.display());
    *selected = Some(root.clone());

    if ask("Preparar e enviar agora?") {
        if let Err(error) = push_changes(&root) {
            eprintln!("\n❌ {error}");
        }
    }
    Ok(())
}

fn ask(question: &str) -> bool {
    print!("{question} [s/N]: ");
    let _ = io::stdout().flush();

    let mut answer = String::new();

    if io::stdin().read_line(&mut answer).is_err() {
        return false;
    }

    matches!(
        answer.trim().to_lowercase().as_str(),
        "s" | "sim"
    )
}

fn protected(path: &str) -> bool {
    let lower = path.to_lowercase();

    for component in lower.split('/') {
        if component == ".git"
            || component == ".github"
            || PROTECTED_NAMES.contains(&component)
            || component.starts_with(".env.")
        {
            return true;
        }
    }

    let filename = lower.rsplit('/').next().unwrap_or("");

    if filename.ends_with(".local") || filename.contains(".local.") {
        return true;
    }

    if let Some(ext) = filename.rsplit('.').next() {
        if filename.contains('.') && PROTECTED_EXTENSIONS.contains(&ext) {
            return true;
        }
    }

    false
}

fn read_changes(dir: &PathBuf) -> Result<Vec<Change>, String> {
    let output = git(
        dir,
        &[
            "status",
            "--porcelain=v1",
            "-z",
            "--untracked-files=all",
        ],
    )?;

    if !output.status.success() {
        return Err("Falha ao consultar o estado do Git.".into());
    }

    let bytes = output.stdout;
    let mut changes = Vec::new();
    let mut index = 0;

    while index < bytes.len() {
        let end = bytes[index..]
            .iter()
            .position(|b| *b == 0)
            .map(|p| index + p)
            .unwrap_or(bytes.len());

        let record = &bytes[index..end];
        index = end + 1;

        if record.len() < 4 {
            continue;
        }

        let status = String::from_utf8_lossy(&record[..2]).to_string();

        let path = String::from_utf8(record[3..].to_vec())
            .map_err(|_| "Nome de arquivo não UTF-8: operação cancelada.".to_string())?;

        let mut original_path: Option<String> = None;

        if status.contains('R') || status.contains('C') {
            if index < bytes.len() {
                let end2 = bytes[index..]
                    .iter()
                    .position(|b| *b == 0)
                    .map(|p| index + p)
                    .unwrap_or(bytes.len());

                original_path = Some(
                    String::from_utf8(bytes[index..end2].to_vec())
                        .map_err(|_| "Caminho original inválido.".to_string())?,
                );

                index = end2 + 1;
            }
        }

        if protected(&path) || original_path.as_deref().is_some_and(protected) {
            println!("🔒 Protegido: {path}");
            continue;
        }

        changes.push(Change { status, path });
    }

    Ok(changes)
}

fn resolve_repository(input: &str) -> Result<PathBuf, String> {
    let directory = PathBuf::from(input.trim())
        .canonicalize()
        .map_err(|e| format!("Diretório inválido: {e}"))?;
    let root = git_ok(&directory, &["rev-parse", "--show-toplevel"])
        .map_err(|e| format!("Não foi possível localizar um repositório Git: {e}"))?;
    PathBuf::from(root)
        .canonicalize()
        .map_err(|e| format!("Não foi possível localizar a raiz do repositório: {e}"))
}

fn read_line(prompt: &str) -> Result<String, String> {
    print!("{prompt}");
    io::stdout().flush().map_err(|e| format!("Erro de saída: {e}"))?;
    let mut value = String::new();
    io::stdin()
        .read_line(&mut value)
        .map_err(|e| format!("Erro ao ler entrada: {e}"))?;
    Ok(value.trim().to_string())
}

fn repository_info(dir: &PathBuf) -> Result<(String, String), String> {
    let branch = git_ok(dir, &["branch", "--show-current"])?;
    if branch.is_empty() {
        return Err("Branch não identificada. Verifique se está em detached HEAD.".into());
    }
    let remote = git_ok(dir, &["remote", "get-url", "origin"])
        .map_err(|_| "Remote 'origin' não configurado.".to_string())?;
    Ok((branch, remote))
}

fn show_repository_status(dir: &PathBuf) -> Result<(), String> {
    let branch = git_ok(dir, &["branch", "--show-current"])?;
    let remote = match git(dir, &["remote", "get-url", "origin"])? {
        output if output.status.success() => {
            String::from_utf8_lossy(&output.stdout).trim().to_string()
        }
        _ => "(não configurado)".into(),
    };
    let status = git_ok(dir, &["status", "--short", "--branch"])?;

    println!("\n📊 ESTADO DO REPOSITÓRIO");
    println!("📁 Pasta: {}", dir.display());
    println!("🌿 Branch: {branch}");
    println!("☁️ Remote: {remote}");
    if status.trim().is_empty() {
        println!("✅ Nenhuma alteração local.");
    } else {
        println!("\n{status}");
    }
    Ok(())
}

fn fetch_remote(dir: &PathBuf) -> Result<(), String> {
    git_network(dir, &["fetch", "origin"])
        .map_err(|e| format!("Falha ao atualizar o GitHub:\n{e}"))?;
    Ok(())
}

fn remote_branch_exists(dir: &PathBuf, branch: &str) -> Result<bool, String> {
    let reference = format!("refs/remotes/origin/{branch}");
    let output = git(dir, &["show-ref", "--verify", "--quiet", &reference])?;
    match output.status.code() {
        Some(0) => Ok(true),
        Some(1) => Ok(false),
        _ => Err(format!(
            "Falha ao verificar a referência remota {}: {}",
            reference,
            String::from_utf8_lossy(&output.stderr)
        )),
    }
}

fn ensure_main(dir: &PathBuf) -> Result<(), String> {
    let (branch, _) = repository_info(dir)?;
    if branch != "main" {
        return Err(format!("Esta limpeza só pode ser executada na branch main. Branch atual: {branch}"));
    }
    Ok(())
}

fn local_commits(dir: &PathBuf) -> Result<(usize, String), String> {
    let count_text = git_ok(dir, &["rev-list", "--count", "origin/main..HEAD"])?;
    let count = count_text
        .parse::<usize>()
        .map_err(|_| "O Git retornou uma contagem inválida de commits.".to_string())?;
    let log = if count > 0 {
        git_ok(dir, &["log", "--oneline", "origin/main..HEAD"])?
    } else {
        String::new()
    };
    Ok((count, log))
}

fn cleanup_safe(dir: &PathBuf) -> Result<(), String> {
    ensure_main(dir)?;
    fetch_remote(dir)?;
    if !remote_branch_exists(dir, "main")? {
        return Err("origin/main não existe. Não é seguro determinar o ponto de retorno.".into());
    }

    let (count, commits) = local_commits(dir)?;
    if count == 0 {
        println!("✅ Não há commits locais exclusivos em relação a origin/main.");
        return Ok(());
    }

    println!("\n🧹 COMMITS LOCAIS QUE SERÃO REMOVIDOS ({count}):\n{commits}");
    println!("A branch main voltará para origin/main.");
    println!("Os arquivos rastreados serão preservados como alterações locais sem stage.");
    println!("Arquivos não rastreados não serão apagados.");
    if !ask("Continuar com a limpeza segura?") {
        println!("Operação cancelada.");
        return Ok(());
    }

    let output = git(dir, &["reset", "--mixed", "origin/main"])?;
    if !output.status.success() {
        return Err(format!("Falha no reset seguro:\n{}", String::from_utf8_lossy(&output.stderr)));
    }
    println!("✅ Commits locais removidos da branch main; arquivos rastreados preservados.");
    Ok(())
}

fn cleanup_all(dir: &PathBuf) -> Result<(), String> {
    ensure_main(dir)?;
    fetch_remote(dir)?;
    if !remote_branch_exists(dir, "main")? {
        return Err("origin/main não existe. Limpeza total cancelada.".into());
    }

    let (count, commits) = local_commits(dir)?;
    let status = git_ok(dir, &["status", "--short"])?;
    if count == 0 && status.is_empty() {
        println!("✅ A branch main já está sincronizada e sem alterações rastreadas.");
        return Ok(());
    }

    println!("\n⚠️ LIMPEZA TOTAL DA MAIN");
    println!("Commits locais que serão removidos: {count}");
    if !commits.is_empty() { println!("{commits}"); }
    if !status.is_empty() { println!("\nEstado atual do repositório:\n{status}"); }
    println!("\nATENÇÃO: git reset --hard descartará alterações em arquivos rastreados.");
    println!("Arquivos não rastreados serão mantidos. origin/main não será alterada.");

    let confirmation = read_line("Digite exatamente APAGAR TUDO para confirmar: ")?;
    if confirmation != "APAGAR TUDO" {
        println!("Confirmação incorreta. Nada foi apagado.");
        return Ok(());
    }

    let output = git(dir, &["reset", "--hard", "origin/main"])?;
    if !output.status.success() {
        return Err(format!("Falha no reset total:\n{}", String::from_utf8_lossy(&output.stderr)));
    }
    println!("✅ main restaurada para origin/main. Alterações rastreadas descartadas.");
    println!("ℹ️ Arquivos não rastreados foram mantidos.");
    Ok(())
}

// Opção 3: Push rápido — prepara, cria commit e envia direto para a branch atual (ex: main)
fn warn_subgit_and_ignored(dir: &PathBuf) {
    let mut nested_gits: Vec<String> = Vec::new();
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name == ".git" {
                continue;
            }
            if path.join(".git").exists() {
                nested_gits.push(name.clone());
            }
            for sub in std::fs::read_dir(&path).into_iter().flatten().flatten() {
                let sp = sub.path();
                if sp.is_dir() && sp.join(".git").exists() {
                    nested_gits.push(format!("{name}/{}", sub.file_name().to_string_lossy()));
                }
            }
        }
    }

    if !nested_gits.is_empty() {
        println!("\n⚠️ SUBPASTA(S) COM .git PRÓPRIO ENCONTRADA(S):");
        for ng in &nested_gits {
            println!("   - {ng} (o Git trata como repositório separado e pode não enviar o conteúdo dela)");
        }
    }

    if let Ok(output) = git(dir, &["status", "--ignored", "--porcelain=v1", "-z"]) {
        if output.status.success() {
            let mut ignored_items: Vec<String> = Vec::new();
            for raw in output.stdout.split(|b| *b == 0) {
                if raw.len() >= 4 && &raw[..2] == b"!!" {
                    if let Ok(p) = String::from_utf8(raw[3..].to_vec()) {
                        if !p.starts_with(".git/") && p != ".git" && !protected(&p) {
                            ignored_items.push(p);
                        }
                    }
                }
            }
            if !ignored_items.is_empty() {
                let total = ignored_items.len();
                println!("\n🙈 ARQUIVOS/PASTAS IGNORADOS POR .gitignore ({total}):");
                for item in ignored_items.iter().take(15) {
                    println!("   - {item}");
                }
                if total > 15 {
                    println!("   ... e mais {} item(ns) ignorado(s).", total - 15);
                }
            }
        }
    }
}

fn push_changes(dir: &PathBuf) -> Result<(), String> {
    let (branch, remote) = repository_info(dir)?;
    println!("\n📁 Repositório: {}\n🌿 Branch: {branch}\n☁️ Remote: {remote}", dir.display());

    warn_subgit_and_ignored(dir);
    let changes = read_changes(dir)?;
    let staged_existing = read_staged_changes(dir)?;

    if changes.is_empty() && staged_existing.is_empty() {
        println!("Nenhuma alteração elegível encontrada.");
        return Ok(());
    }

    if !changes.is_empty() {
        println!("\n📋 ALTERAÇÕES QUE SERÃO ENVIADAS:");
        for change in &changes {
            let description = match change.status.as_str() {
                "??" => "NOVO",
                " D" | "D " | "DD" => "REMOVIDO",
                _ => "MODIFICADO",
            };
            println!("  [{description}] {}", change.path);
        }

        let mut add_args = vec!["add".to_string(), "-A".to_string(), "--".to_string()];
        for change in &changes {
            add_args.push(format!(":(literal){}", change.path));
        }
        let refs: Vec<&str> = add_args.iter().map(String::as_str).collect();
        let output = git(dir, &refs)?;
        if !output.status.success() {
            return Err(format!(
                "Falha ao preparar arquivos:\n{}",
                String::from_utf8_lossy(&output.stderr)
            ));
        }
    }

    let staged_changes = read_staged_changes(dir)?;
    if staged_changes.is_empty() {
        println!("Nada preparado para commit.");
        return Ok(());
    }
    if staged_changes.iter().any(|change| protected(&change.path)) {
        return Err("Um arquivo protegido apareceu no stage. Commit bloqueado por segurança.".into());
    }

    let summary = git_ok(dir, &["diff", "--cached", "--stat"])?;
    println!("\n📦 RESUMO:\n{summary}");

    let raw_message = read_line("Mensagem do commit (Enter = \"update\"): ")?;
    let message = if raw_message.is_empty() {
        "update".to_string()
    } else {
        raw_message
    };

    let commit = git(dir, &["commit", "-m", &message])?;
    if !commit.status.success() {
        return Err(format!(
            "Falha no commit:\n{}",
            String::from_utf8_lossy(&commit.stderr)
        ));
    }
    println!("✅ Commit local criado: \"{message}\"");

    fetch_remote(dir)?;
    if remote_branch_exists(dir, &branch)? {
        let remote_ref = format!("origin/{branch}");
        let ancestor = git(dir, &["merge-base", "--is-ancestor", &remote_ref, "HEAD"])?;
        if ancestor.status.code() == Some(1) {
            println!("🔄 Atualizando branch local com {remote_ref} antes do push...");
            let rebase = git(dir, &["rebase", &remote_ref])?;
            if !rebase.status.success() {
                let _ = git(dir, &["rebase", "--abort"]);
                return Err(format!(
                    "Há conflito entre o seu código e o que está na {branch} no GitHub:\n{}",
                    String::from_utf8_lossy(&rebase.stderr)
                ));
            }
        }
    }

    git_network(dir, &["push", "-u", "origin", &branch])
        .map_err(|e| format!("Commit local salvo, mas o push falhou:\n{e}"))?;

    println!("🚀 Enviado para {branch} com sucesso!");
    Ok(())
}

// Opção 8: Resetar / desvincular o repositório remoto (origin) e limpar seleção
fn reset_repository_link(selected: &mut Option<PathBuf>) -> Result<(), String> {
    let dir = match selected.as_ref() {
        Some(path) => path.clone(),
        None => {
            let current = env::current_dir()
                .map_err(|e| format!("Não foi possível obter a pasta atual: {e}"))?;
            resolve_repository(&current.to_string_lossy())?
        }
    };

    println!("\n🔄 RESETAR VÍNCULO DO REPOSITÓRIO");
    println!("📁 Pasta: {}", dir.display());

    let remote_url = match git(&dir, &["remote", "get-url", "origin"])? {
        output if output.status.success() => {
            let url = String::from_utf8_lossy(&output.stdout).trim().to_string();
            println!("☁️ Remote atual (origin): {url}");
            Some(url)
        }
        _ => {
            println!("ℹ️ Nenhum remote 'origin' configurado nesta pasta.");
            None
        }
    };

    if !ask("Remover o vínculo com o GitHub (origin) e resetar a seleção no Grifo Git?") {
        println!("Operação cancelada.");
        return Ok(());
    }

    if remote_url.is_some() {
        let output = git(&dir, &["remote", "remove", "origin"])?;
        if !output.status.success() {
            return Err(format!(
                "Falha ao remover o remote 'origin'; a seleção local foi mantida:\n{}",
                String::from_utf8_lossy(&output.stderr).trim()
            ));
        }
    }
    *selected = None;

    println!("✅ Vínculo 'origin' removido e seleção resetada! Seus arquivos locais não foram tocados.");
    println!("💡 Use a opção 4 para ligar esta pasta a outro repositório do GitHub.");
    Ok(())
}

// Opção 9: Sincronizar espelho completo — deixa o GitHub exatamente igual à pasta local
fn sync_mirror_project(dir: &PathBuf) -> Result<(), String> {
    let (branch, remote) = repository_info(dir)?;
    println!("\n🪞 SINCRONIZAR ESPELHO COMPLETO (LOCAL -> GITHUB)");
    println!("📁 Pasta local: {}\n🌿 Branch: {branch}\n☁️ Remote: {remote}", dir.display());
    println!("⚠️ Este modo faz o GitHub ficar EXATAMENTE igual à sua pasta local:");
    println!("   - Arquivos novos ou alterados aqui serão enviados.");
    println!("   - Arquivos que existem no GitHub mas não existem aqui serão REMOVIDOS lá.");
    println!("   - Arquivos protegidos (.env, .github, chaves, bancos locais) continuam ignorados.");

    fetch_remote(dir)?;
    if remote_branch_exists(dir, &branch)? {
        let remote_ref = format!("origin/{branch}");
        let ancestor = git(dir, &["merge-base", "--is-ancestor", &remote_ref, "HEAD"])?;
        if ancestor.status.code() == Some(1) {
            println!("🔄 Alinhando base do histórico com {remote_ref} sem alterar seus arquivos locais...");
            git_ok(dir, &["reset", "--mixed", &remote_ref])?;
        }
    }

    let changes = read_changes(dir)?;
    if changes.is_empty() {
        let ahead = git_ok(dir, &["rev-list", "--count", &format!("origin/{branch}..HEAD")])
            .unwrap_or_else(|_| "0".into());
        if ahead == "0" {
            println!("✅ O GitHub já está exatamente igual à sua pasta local!");
            return Ok(());
        }
    } else {
        println!("\n📋 ALTERAÇÕES PARA DEIXAR TUDO IGUAL:");
        for change in &changes {
            let description = match change.status.as_str() {
                "??" => "NOVO",
                " D" | "D " | "DD" => "REMOVIDO",
                _ => "MODIFICADO",
            };
            println!("  [{description}] {}", change.path);
        }

        if !ask("Confirmar sincronização completa para deixar o GitHub idêntico a esta pasta?") {
            println!("Operação cancelada.");
            return Ok(());
        }

        let mut add_args = vec!["add".to_string(), "-A".to_string(), "--".to_string()];
        for change in &changes {
            add_args.push(format!(":(literal){}", change.path));
        }
        let refs: Vec<&str> = add_args.iter().map(String::as_str).collect();
        let output = git(dir, &refs)?;
        if !output.status.success() {
            return Err(format!(
                "Falha ao preparar arquivos:\n{}",
                String::from_utf8_lossy(&output.stderr)
            ));
        }

        let staged_changes = read_staged_changes(dir)?;
        if staged_changes.iter().any(|change| protected(&change.path)) {
            return Err("Um arquivo protegido apareceu no stage. Operação bloqueada por segurança.".into());
        }

        if !staged_changes.is_empty() {
            let summary = git_ok(dir, &["diff", "--cached", "--stat"])?;
            println!("\n📦 RESUMO DO ESPELHO:\n{summary}");

            let raw_message = read_line("Mensagem do commit (Enter = \"sync: projeto completo\"): ")?;
            let message = if raw_message.is_empty() {
                "sync: projeto completo".to_string()
            } else {
                raw_message
            };

            let commit = git(dir, &["commit", "-m", &message])?;
            if !commit.status.success() {
                return Err(format!(
                    "Falha ao criar commit:\n{}",
                    String::from_utf8_lossy(&commit.stderr)
                ));
            }
            println!("✅ Commit criado: \"{message}\"");
        }
    }

    git_network(dir, &["push", "-u", "origin", &branch])
        .map_err(|e| format!("Falha ao enviar espelho para o GitHub:\n{e}"))?;

    println!("🚀 Sincronização concluída! O GitHub agora está igual à sua pasta local.");
    Ok(())
}

fn find_nested_git_dirs(dir: &PathBuf) -> Vec<(String, PathBuf)> {
    let mut found: Vec<(String, PathBuf)> = Vec::new();
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name == ".git" {
                continue;
            }
            let git_dir = path.join(".git");
            if git_dir.exists() {
                found.push((name.clone(), git_dir));
            }
            for sub in std::fs::read_dir(&path).into_iter().flatten().flatten() {
                let sp = sub.path();
                if sp.is_dir() {
                    let sgit = sp.join(".git");
                    if sgit.exists() {
                        found.push((format!("{name}/{}", sub.file_name().to_string_lossy()), sgit));
                    }
                }
            }
        }
    }
    found
}

// Opção 10: Remover pastas .git aninhadas dentro de subpastas com confirmação
fn remove_nested_git_dirs(dir: &PathBuf) -> Result<(), String> {
    println!("\n🧹 REMOVER PASTAS .git ANINHADAS EM SUBPASTAS");
    println!("📁 Repositório base: {}", dir.display());

    let nested = find_nested_git_dirs(dir);
    if nested.is_empty() {
        println!("✅ Nenhuma pasta .git aninhada encontrada nas subpastas.");
        return Ok(());
    }

    println!("\n⚠️ PASTAS .git ANINHADAS ENCONTRADAS:");
    for (rel, git_path) in &nested {
        println!("   - {rel}/.git ({})", git_path.display());
    }
    println!("\nℹ️ Remover essas pastas .git apaga apenas o histórico Git interno dessas subpastas.");
    println!("   Os arquivos do projeto dentro das subpastas NÃO são apagados.");

    if !ask("Confirmar remoção das pastas .git listadas acima?") {
        println!("Operação cancelada.");
        return Ok(());
    }

    let mut removed_count = 0usize;
    for (rel, git_path) in &nested {
        if !git_path.exists() {
            continue;
        }
        let res = if git_path.is_dir() {
            std::fs::remove_dir_all(git_path)
        } else {
            std::fs::remove_file(git_path)
        };
        match res {
            Ok(()) => {
                println!("✅ Removido: {rel}/.git");
                removed_count += 1;
            }
            Err(e) => {
                eprintln!("❌ Falha ao remover {rel}/.git: {e}");
            }
        }
    }

    println!("🎯 Concluído! {removed_count} pasta(s) .git aninhada(s) removida(s).");
    println!("💡 Agora os arquivos dessas subpastas podem ser enviados normalmente pelas opções 3 ou 9.");
    Ok(())
}

fn initial_repository() -> Option<PathBuf> {
    let current = env::current_dir().ok()?;
    match resolve_repository(&current.to_string_lossy()) {
        Ok(root) => Some(root),
        Err(error) => {
            println!("ℹ️ Diretório atual: {}", current.display());
            println!("ℹ️ {error}");
            None
        }
    }
}

fn run() -> Result<(), String> {
    println!("\n🦅 GRIFO GIT — Gerenciador de envios\n");
    let mut selected_repo = initial_repository();
    match &selected_repo {
        Some(path) => println!("📁 Repositório inicial: {}", path.display()),
        None => println!("📁 Nenhum repositório válido selecionado. Escolha a opção 4."),
    }

    loop {
        println!("\n================ MENU PRINCIPAL ================");
        println!("1: Consultar / instalar Git e GitHub CLI (gh)");
        println!("2: Verificar / conectar conta do GitHub (gh auth)");
        println!("3: Push rápido — preparar, criar commit e enviar");
        println!("4: Escolher repositório do GitHub (lista) e ligar a uma pasta");
        println!("5: Apagar commits com segurança (preserva arquivos)");
        println!("6: Apagar commits e limpar alterações rastreadas");
        println!("7: Escolher repositório local pelo caminho da pasta");
        println!("8: Resetar / desvincular repositório (origin e seleção)");
        println!("9: Espelho completo — deixar GitHub idêntico à pasta local");
        println!("10: Remover .git de subpastas (com confirmação)");
        println!("11: Criar repositório no GitHub e enviar");
        println!("12: Ver estado do repositório selecionado");
        println!("0: Sair");
        println!("=================================================");
        let choice = read_line("Escolha uma opção: ")?;

        match choice.as_str() {
            "1" => {
                if let Err(error) = check_or_install_tools() {
                    eprintln!("\n❌ {error}");
                }
            }
            "2" => {
                if let Err(error) = check_or_auth_gh() {
                    eprintln!("\n❌ {error}");
                }
            }
            "3" => match selected_repo.as_ref() {
                Some(dir) => if let Err(error) = push_changes(dir) { eprintln!("\n❌ {error}"); },
                None => println!("❌ Escolha um repositório primeiro (opção 4)."),
            },
            "4" => {
                if let Err(error) = connect_to_github(&mut selected_repo) {
                    eprintln!("\n❌ {error}");
                }
            }
            "5" => match selected_repo.as_ref() {
                Some(dir) => if let Err(error) = cleanup_safe(dir) { eprintln!("\n❌ {error}"); },
                None => println!("❌ Escolha um repositório primeiro (opção 4)."),
            },
            "6" => match selected_repo.as_ref() {
                Some(dir) => if let Err(error) = cleanup_all(dir) { eprintln!("\n❌ {error}"); },
                None => println!("❌ Escolha um repositório primeiro (opção 4)."),
            },
            "7" => {
                let path = read_line(
                    "Pasta LOCAL do projeto (Enter = diretório atual / $(pwd)): "
                )?;
                let local_path = if path.is_empty() {
                    env::current_dir()
                        .map_err(|e| format!("Não foi possível obter o diretório atual: {e}"))?
                        .to_string_lossy()
                        .to_string()
                } else {
                    path
                };

                match resolve_repository(&local_path) {
                    Ok(root) => {
                        println!("✅ Repositório local selecionado: {}", root.display());
                        selected_repo = Some(root);
                    }
                    Err(error) => eprintln!("❌ {error}"),
                }
            }
            "8" => {
                if let Err(error) = reset_repository_link(&mut selected_repo) {
                    eprintln!("\n❌ {error}");
                }
            }
            "9" => match selected_repo.as_ref() {
                Some(dir) => if let Err(error) = sync_mirror_project(dir) { eprintln!("\n❌ {error}"); },
                None => println!("❌ Escolha um repositório primeiro (opção 4)."),
            },
            "10" => match selected_repo.as_ref() {
                Some(dir) => if let Err(error) = remove_nested_git_dirs(dir) { eprintln!("\n❌ {error}"); },
                None => println!("❌ Escolha um repositório primeiro (opção 4)."),
            },
            "11" => {
                if let Err(error) = create_github_repo(&mut selected_repo) {
                    eprintln!("\n❌ {error}");
                }
            }
            "12" => match selected_repo.as_ref() {
                Some(dir) => if let Err(error) = show_repository_status(dir) { eprintln!("\n❌ {error}"); },
                None => println!("❌ Escolha um repositório primeiro (opção 7)."),
            },
            "0" => { println!("Até a próxima! 🦅"); return Ok(()); }
            _ => println!("Opção inválida. Escolha 1 a 12 ou 0 para sair."),
        }
    }
}

fn read_staged_changes(dir: &PathBuf) -> Result<Vec<Change>, String> {
    let output = git(
        dir,
        &["diff", "--cached", "--name-only", "-z"],
    )?;

    if !output.status.success() {
        return Err("Não foi possível verificar os arquivos preparados.".into());
    }

    let mut changes = Vec::new();

    for entry in output.stdout.split(|b| *b == 0) {
        if entry.is_empty() {
            continue;
        }

        let path = String::from_utf8(entry.to_vec())
            .map_err(|_| "Nome de arquivo preparado inválido.".to_string())?;

        changes.push(Change {
            status: "STAGED".into(),
            path,
        });
    }

    Ok(changes)
}

fn main() {
    if let Err(error) = run() {
        eprintln!("\n❌ GRIFO GIT: {error}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::valid_github_repo_name;

    #[test]
    fn accepts_repository_and_owner_repository_names() {
        assert!(valid_github_repo_name("grifo-git"));
        assert!(valid_github_repo_name("owner/grifo_git.2"));
    }

    #[test]
    fn rejects_invalid_repository_names() {
        for name in ["", "/repo", "owner/", "owner/a/b", "..", "repo name", "repo;gh"] {
            assert!(!valid_github_repo_name(name), "accepted invalid name: {name}");
        }
    }
}
