
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;

#[derive(Debug)]
struct Particao {
    dispositivo: String,
    uuid: String,
    tipo: String,
    tamanho: String,
    montagem: String,
}

// ==========================================
// LISTAR PARTIÇÕES BTRFS
// ==========================================

fn buscar_particoes() -> Vec<Particao> {
    let output = Command::new("lsblk")
    .args([
        "--json",
        "--paths",
        "--output",
        "NAME,UUID,FSTYPE,SIZE,TYPE,MOUNTPOINTS",
    ])
    .output()
    .expect("Erro ao executar lsblk");

    if !output.status.success() {
        panic!("Não foi possível listar as partições.");
    }

    let json: Value = serde_json::from_slice(&output.stdout)
    .expect("Erro ao interpretar JSON do lsblk");

    let mut particoes = Vec::new();

    fn percorrer(
        dispositivos: &Value,
        particoes: &mut Vec<Particao>,
    ) {
        if let Some(lista) = dispositivos.as_array() {
            for item in lista {
                let tipo = item["type"].as_str().unwrap_or("");
                let sistema = item["fstype"].as_str().unwrap_or("");
                let uuid = item["uuid"].as_str().unwrap_or("");

                if tipo == "part"
                    && sistema == "btrfs"
                    && !uuid.is_empty()
                    {
                        let montagem = item["mountpoints"]
                        .as_array()
                        .and_then(|a| a.iter().find_map(|v| v.as_str()))
                        .unwrap_or("Não montada");

                        particoes.push(Particao {
                            dispositivo: item["name"]
                            .as_str()
                            .unwrap_or("")
                            .to_string(),

                                       uuid: uuid.to_string(),

                                       tipo: sistema.to_string(),

                                       tamanho: item["size"]
                                       .as_str()
                                       .unwrap_or("Desconhecido")
                                       .to_string(),

                                       montagem: montagem.to_string(),
                        });
                    }

                    if let Some(children) = item.get("children") {
                        percorrer(children, particoes);
                    }
            }
        }
    }

    percorrer(&json["blockdevices"], &mut particoes);

    particoes
}

// ==========================================
// VERIFICAR ROOT
// ==========================================

fn verificar_root() -> bool {
    let output = Command::new("id")
    .arg("-u")
    .output()
    .expect("Erro ao verificar permissões");

    String::from_utf8_lossy(&output.stdout).trim() == "0"
}

// ==========================================
// SOLICITAR TEXTO
// ==========================================

fn solicitar_texto(mensagem: &str) -> String {
    print!("{}", mensagem);
    io::stdout().flush().unwrap();

    let mut entrada = String::new();

    io::stdin()
    .read_line(&mut entrada)
    .unwrap();

    entrada.trim().to_string()
}

// ==========================================
// ADICIONAR AO FSTAB
// ==========================================

fn adicionar_fstab(
    uuid: &str,
    nome_pasta: &str,
) -> io::Result<()> {

    let pasta = format!("/media/{}", nome_pasta);

    let fstab = "/etc/fstab";

    // Ler fstab atual
    let conteudo = fs::read_to_string(fstab)?;

    // Verificar duplicações
    for linha in conteudo.lines() {

        let linha = linha.trim();

        if linha.is_empty() || linha.starts_with('#') {
            continue;
        }

        let campos: Vec<&str> = linha.split_whitespace().collect();

        if campos.len() < 2 {
            continue;
        }

        if campos[0] == format!("UUID={}", uuid) {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "Este UUID já existe no fstab.",
            ));
        }

        if campos[1] == pasta {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "Esta pasta já está configurada no fstab.",
            ));
        }
    }

    // Verificar se o diretório já existe
    if fs::exists(&pasta)? {
        if !fs::metadata(&pasta)?.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "Já existe um arquivo com esse nome.",
            ));
        }
    } else {
        fs::create_dir_all(&pasta)?;
    }

    // Criar backup
    let timestamp = SystemTime::now()
    .duration_since(UNIX_EPOCH)
    .unwrap()
    .as_secs();

    let backup = format!(
        "/etc/fstab.backup.{}",
        timestamp
    );

    fs::copy(fstab, &backup)?;

    // Criar linha do fstab
    let comando = format!(
        "UUID={} {} btrfs defaults,nofail,x-systemd.device-timeout=5s 0 0\n",
        uuid,
        pasta
    );

    // Adicionar ao fstab
    let mut arquivo = OpenOptions::new()
    .append(true)
    .open(fstab)?;

    if !conteudo.is_empty() && !conteudo.ends_with('\n') {
        arquivo.write_all(b"\n")?;
    }

    arquivo.write_all(comando.as_bytes())?;
    arquivo.sync_all()?;

    println!("\n========================================");
    println!("       CONFIGURAÇÃO CONCLUÍDA");
    println!("========================================");

    println!("UUID: {}", uuid);
    println!("Pasta: {}", pasta);
    println!("Backup: {}", backup);

    println!("\nEntrada adicionada ao /etc/fstab!");

    // Atualizar systemd
    let status = Command::new("systemctl")
    .arg("daemon-reload")
    .status();

    if let Ok(status) = status {
        if !status.success() {
            println!("Aviso: não foi possível recarregar o systemd.");
        }
    }

    Ok(())
}

// ==========================================
// MAIN
// ==========================================

fn main() {

    println!("========================================");
    println!("     🐼 GERENCIADOR DE PARTIÇÕES");
    println!("========================================");

    // Verificar permissões
    if !verificar_root() {
        println!("\nExecute o programa com sudo.");
        return;
    }

    // Buscar partições
    let particoes = buscar_particoes();

    if particoes.is_empty() {
        println!("\nNenhuma partição BTRFS encontrada.");
        return;
    }

    // Listar partições
    println!("\nPARTIÇÕES DISPONÍVEIS:\n");

    for (i, p) in particoes.iter().enumerate() {

        println!(" [{}] {}", i + 1, p.dispositivo);
        println!("     UUID: {}", p.uuid);
        println!("     Tipo: {}", p.tipo);
        println!("     Tamanho: {}", p.tamanho);
        println!("     Montagem: {}", p.montagem);
        println!();
    }

    println!(" [0] Sair");

    // Escolher partição
    let escolha = solicitar_texto(
        "\nEscolha uma partição: "
    );

    let numero: usize = match escolha.parse() {
        Ok(n) => n,
        Err(_) => {
            println!("Opção inválida.");
            return;
        }
    };

    if numero == 0 {
        println!("Saindo...");
        return;
    }

    if numero > particoes.len() {
        println!("Partição não encontrada.");
        return;
    }

    // Guardar UUID em variável
    let uuid = particoes[numero - 1].uuid.clone();

    println!("\nUUID selecionado: {}", uuid);

    // Solicitar nome da pasta
    let nome_pasta = solicitar_texto(
        "\nDigite o nome da pasta: "
    );

    // Validar nome da pasta
    if nome_pasta.is_empty()
        || !nome_pasta.chars().all(|c| {
            c.is_ascii_alphanumeric()
            || c == '_'
        || c == '-'
        })
        {
            println!("Nome inválido.");
            println!("Use letras, números, - ou _.");
            return;
        }

        // Confirmar operação
        println!("\n========================================");
        println!("UUID: {}", uuid);
        println!("Diretório: /media/{}", nome_pasta);
        println!("Sistema: BTRFS");
        println!("========================================");

        let confirmar = solicitar_texto(
            "\nDeseja adicionar ao fstab? [s/N]: "
        );

        if confirmar.to_lowercase() != "s" {
            println!("Operação cancelada.");
            return;
        }

        // Adicionar ao fstab
        match adicionar_fstab(&uuid, &nome_pasta) {

            Ok(_) => {
                println!("\nOperação finalizada com sucesso!");
            }

            Err(e) => {
                println!("\nErro: {}", e);
            }
        }
}
