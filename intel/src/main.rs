
use std::fs;
use std::io::{self, Write};
use std::process::{Command, exit};

struct CpuInfo {
    vendor: String,
    model: String,
}

struct GpuInfo {
    pci_id: String,
    driver: String,
    description: String,
}

fn pause() {
    println!("\nPressione ENTER para continuar...");
    let mut input = String::new();
    let _ = io::stdin().read_line(&mut input);
}

fn read_input() -> String {
    let mut input = String::new();
    let _ = io::stdin().read_line(&mut input);
    input.trim().to_string()
}

// Verifica privilégios administrativos
fn check_root() {
    let output = Command::new("id")
    .arg("-u")
    .output()
    .expect("Não foi possível verificar o usuário.");

    let uid = String::from_utf8_lossy(&output.stdout);

    if uid.trim() != "0" {
        println!("[!] Permissão administrativa necessária.");
        println!("[+] Solicitando sudo...\n");

        let executable = std::env::current_exe()
        .expect("Não foi possível localizar o executável.");

        let status = Command::new("sudo")
        .arg(executable)
        .args(std::env::args().skip(1))
        .status()
        .expect("Não foi possível executar sudo.");

        exit(status.code().unwrap_or(1));
    }
}

// Verifica se o sistema utiliza APT
fn check_system() -> bool {
    let content = fs::read_to_string("/etc/os-release")
    .unwrap_or_default();

    let supported = content.lines().any(|line| {
        if let Some(value) = line.strip_prefix("ID=") {
            let id = value.trim_matches('"');
            return id == "ubuntu";
        }

        if let Some(value) = line.strip_prefix("ID_LIKE=") {
            let id_like = value.trim_matches('"');
            return id_like.contains("ubuntu")
            || id_like.contains("debian");
        }

        false
    });

    let apt = Command::new("apt-get")
    .arg("--version")
    .output()
    .is_ok();

    supported && apt
}

// Identifica a CPU instalada
fn detect_cpu() -> CpuInfo {
    let content = fs::read_to_string("/proc/cpuinfo")
    .unwrap_or_default();

    let mut vendor = String::from("Desconhecido");
    let mut model = String::from("Desconhecido");

    for line in content.lines() {
        if line.starts_with("vendor_id") {
            vendor = line
            .split(':')
            .nth(1)
            .unwrap_or("")
            .trim()
            .to_string();
        }

        if line.starts_with("model name") {
            model = line
            .split(':')
            .nth(1)
            .unwrap_or("")
            .trim()
            .to_string();
        }

        if vendor != "Desconhecido"
            && model != "Desconhecido"
            {
                break;
            }
    }

    CpuInfo { vendor, model }
}

// Identifica GPUs Intel através do PCI
fn detect_intel_gpu() -> Vec<GpuInfo> {
    let mut gpus = Vec::new();

    let entries = match fs::read_dir("/sys/bus/pci/devices") {
        Ok(entries) => entries,
        Err(_) => return gpus,
    };

    for entry in entries.flatten() {
        let path = entry.path();

        let vendor = fs::read_to_string(path.join("vendor"))
        .unwrap_or_default();

        let class = fs::read_to_string(path.join("class"))
        .unwrap_or_default();

        // 0x8086 = Intel
        // 0x03 = controlador gráfico
        if vendor.trim() != "0x8086"
            || !class.trim().starts_with("0x03")
            {
                continue;
            }

            let pci_id = entry.file_name()
            .to_string_lossy()
            .to_string();

        let device = fs::read_to_string(path.join("device"))
        .unwrap_or_default()
        .trim()
        .to_string();

        let driver = fs::read_link(path.join("driver"))
        .ok()
        .and_then(|p| {
            p.file_name()
            .map(|n| n.to_string_lossy().to_string())
        })
        .unwrap_or_else(|| "Não identificado".to_string());

        // Tenta obter o nome comercial usando lspci
        let description = Command::new("lspci")
        .args(["-s", &pci_id])
        .output()
        .ok()
        .map(|output| {
            String::from_utf8_lossy(&output.stdout)
            .trim()
            .to_string()
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("Dispositivo Intel PCI ({})", device));

        gpus.push(GpuInfo {
            pci_id,
            driver,
            description,
        });
    }

    gpus
}

// Executa comandos do sistema
fn run_command(program: &str, args: &[&str]) -> bool {
    println!("\n[+] Executando: {} {}", program, args.join(" "));

    match Command::new(program).args(args).status() {
        Ok(status) => status.success(),
        Err(error) => {
            println!("[ERRO] {}", error);
            false
        }
    }
}

// Instala os componentes da CPU Intel
fn install_intel_cpu() -> bool {
    println!("\n========================================");
    println!("       INSTALAÇÃO CPU INTEL");
    println!("========================================");

    println!("[+] Pacote: intel-microcode");

    if !run_command("apt-get", &["install", "-y", "intel-microcode"]) {
        println!("[ERRO] Falha ao instalar microcódigo Intel.");
        return false;
    }

    println!("\n[OK] Microcódigo Intel instalado.");
    true
}

// Instala os componentes gráficos Intel
fn install_intel_gpu() -> bool {
    println!("\n========================================");
    println!("       INSTALAÇÃO GPU INTEL");
    println!("========================================");

    let packages = [
        "linux-firmware",
        "mesa-vulkan-drivers",
        "mesa-va-drivers",
        "intel-media-va-driver",
        "i965-va-driver",
        "vainfo",
        "mesa-utils",
    ];

    println!("\nPacotes selecionados:");

    for package in packages {
        println!(" [+] {}", package);
    }

    let mut args = vec!["install", "-y"];
    args.extend(packages.iter().copied());

    if !run_command("apt-get", &args) {
        println!("\n[ERRO] Falha na instalação gráfica.");
        return false;
    }

    println!("\n[OK] Componentes gráficos instalados.");
    true
}

// Verifica os componentes após instalação
fn verify_installation() {
    println!("\n========================================");
    println!("       VERIFICAÇÃO FINAL");
    println!("========================================");

    let checks = [
        "intel-microcode",
        "mesa-vulkan-drivers",
        "mesa-va-drivers",
        "intel-media-va-driver",
        "i965-va-driver",
        "vainfo",
    ];

    for package in checks {
        let result = Command::new("dpkg-query")
        .args([
            "-W",
            "-f=${Status}",
            package,
        ])
        .output();

        match result {
            Ok(output) => {
                let status = String::from_utf8_lossy(&output.stdout);

                if status.trim() == "install ok installed" {
                    println!("[OK] {}", package);
                } else {
                    println!("[!] {} não instalado", package);
                }
            }
            Err(_) => println!("[!] Não foi possível verificar {}", package),
        }
    }

    println!("\nArquitetura: {}", std::env::consts::ARCH);

    println!("\nGPU renderizada pelo sistema:");

    let _ = Command::new("ls")
    .args(["-l", "/dev/dri"])
    .status();
}

// Menu Intel
fn intel_menu() {
    println!("\n========================================");
    println!("          DETECÇÃO INTEL");
    println!("========================================");

    let cpu = detect_cpu();

    println!("\nCPU: {}", cpu.model);
    println!("Fabricante: {}", cpu.vendor);
    println!("Arquitetura: {}", std::env::consts::ARCH);

    if cpu.vendor != "GenuineIntel" {
        println!("\n[ERRO] Sua CPU não é Intel.");
        println!("Nenhuma instalação foi realizada.");
        pause();
        return;
    }

    println!("\n[OK] Processador Intel identificado.");

    let gpus = detect_intel_gpu();

    if gpus.is_empty() {
        println!("\n[!] Nenhuma GPU Intel foi detectada.");
        println!("[!] A instalação gráfica será ignorada.");
    } else {
        println!("\nGPUs Intel encontradas:");

        for gpu in &gpus {
            println!("\n[+] {}", gpu.description);
            println!("    PCI: {}", gpu.pci_id);
            println!("    Driver atual: {}", gpu.driver);
        }
    }

    println!("\n========================================");
    println!("          INSTALAÇÃO");
    println!("========================================");

    println!("[1] Instalar CPU + GPU Intel");
    println!("[2] Instalar somente CPU Intel");
    println!("[0] Voltar");

    print!("\nEscolha: ");
    let _ = io::stdout().flush();

    match read_input().as_str() {
        "1" => {
            println!("\nDeseja continuar? (s/n): ");

            if read_input().to_lowercase() != "s" {
                println!("\nOperação cancelada.");
                return;
            }

            if !run_command("apt-get", &["update"]) {
                println!("[ERRO] Falha ao atualizar APT.");
                return;
            }

            let cpu_ok = install_intel_cpu();

            let gpu_ok = if !gpus.is_empty() {
                install_intel_gpu()
            } else {
                true
            };

            if cpu_ok && gpu_ok {
                verify_installation();
                println!("\n[OK] Processo concluído.");
                println!("[!] Reinicie o computador para carregar o microcódigo.");
            } else {
                println!("\n[!] Instalação concluída com erros.");
            }
        }

        "2" => {
            println!("\nDeseja instalar o microcódigo? (s/n): ");

            if read_input().to_lowercase() != "s" {
                return;
            }

            if run_command("apt-get", &["update"])
                && install_intel_cpu()
                {
                    verify_installation();
                }
        }

        "0" => return,

        _ => println!("\n[!] Opção inválida."),
    }

    pause();
}

// Menu principal
fn main() {
    check_root();

    loop {
        println!("\n");
        println!("========================================");
        println!("       INSTALADOR DE DRIVERS RUST");
        println!("========================================");

        println!("\n[1] Intel");
        println!("[2] AMD");
        println!("[3] NVIDIA");
        println!("[4] Placa de vídeo AMD");
        println!("[0] Sair");

        print!("\nEscolha: ");
        let _ = io::stdout().flush();

        match read_input().as_str() {
            "1" => {
                if !check_system() {
                    println!("\n[ERRO] Sistema não suportado.");
                    println!("Este instalador requer Ubuntu/Debian e APT.");
                    pause();
                    continue;
                }

                intel_menu();
            }

            "2" => {
                println!("\n[!] Suporte AMD ainda não implementado.");
                pause();
            }

            "3" => {
                println!("\n[!] Suporte NVIDIA ainda não implementado.");
                pause();
            }

            "4" => {
                println!("\n[!] Suporte para GPU AMD ainda não implementado.");
                pause();
            }

            "0" => {
                println!("\nEncerrando instalador...");
                break;
            }

            _ => println!("\n[!] Opção inválida."),
        }
    }
}
