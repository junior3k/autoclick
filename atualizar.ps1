#requires -Version 7.0
<#
.SYNOPSIS
    Aplica no projeto o zip enviado pelo Claude (autoclick_X.Y.Z.zip), copiando cada arquivo para o lugar certo.

.DESCRIPTION
    - Sem parâmetros: usa o zip com "autoclick" no nome MAIS NOVO (Downloads, pasta do projeto, pasta acima ou Área de Trabalho) e atualiza
      a pasta onde este script está.
    - Só copia o que é novo ou mudou (compara SHA-256) e mostra: "+" novo, "~" alterado.
    - NUNCA mexe em: .git, .venv, seus dados (botoes, botoes.json, gravacoes, gravacao.json, rotina.json, jogos,
      autoclick_gui.json, logs, historico, erros, backup, build, dist, _release...) nem em
      rust/app/publicacao.json (se o endereço do site já estiver preenchido) e nos .py antigos de chave/endereço.
    - A partir da 0.38.0 todo o Python mora em legacy/. Na primeira vez, o script MOVE sozinho para legacy/ o que
      ainda estiver na raiz (autoclick, tests, tools, pyproject.toml, uv.lock, autoclick_inteligente.py, autoclick.spec,
      construir_exe.bat, iniciar.bat, iniciar.vbs, botoes.exemplo.json), com suas chaves e dados junto. O zip nunca
      leva a pasta legacy/autoclick: ela só muda de lugar.
    - Arquivos que existiam e sumiram do zip são só LISTADOS; com -RemoverObsoletos eles são apagados.
    - Limpa o que não deve ficar no repositório: a pasta de compilação do Rust (rust\target e parecidas), arquivos
      gerados pelo Tauri e lixo de build. Apaga do disco, tira do índice do git (git rm --cached; nada do seu código
      é tocado) e garante as linhas certas no .gitignore. Use -ManterCompilacao para não apagar a pasta target (a
      próxima compilação segue rápida; ela só deixa de ser versionada) ou -SemLimpeza para pular tudo isso.
    - Depois da limpeza roda sozinho: git add -A ; git commit -m "<versão>" ; git push origin main
      (use -SemGit para só atualizar os arquivos e não enviar nada).
    - A tag NÃO é criada: quando o CI ficar verde, o script só mostra os dois comandos da tag
      (git tag v<versão> ; git push origin v<versão>) para você rodar.

.PARAMETER Zip
    Caminho do zip. Padrão: o autoclick_*.zip mais recente em Downloads ou na pasta do projeto.

.PARAMETER Projeto
    Pasta do projeto. Padrão: a pasta deste script.

.PARAMETER RemoverObsoletos
    Apaga (em legacy/tests, legacy/tools, site, perfis e .github) os arquivos que não existem mais no zip.

.PARAMETER Simular
    Só mostra o que seria feito; não altera nada.

.PARAMETER ManterCompilacao
    Na limpeza, não apaga a pasta rust\target do disco (só garante que ela fica fora do git).

.PARAMETER SemLimpeza
    Pula a limpeza dos arquivos de compilação e do .gitignore.

.PARAMETER SemGit
    Não roda git add/commit/push: só atualiza os arquivos (e limpa).

.EXAMPLE
    pwsh .\atualizar.ps1
    pwsh .\atualizar.ps1 -Simular
    pwsh .\atualizar.ps1 -Zip "$HOME\Downloads\autoclick_0.13.7.zip" -RemoverObsoletos
#>
[CmdletBinding()]
param(
    [string]$Zip,
    [string]$Projeto,
    [switch]$RemoverObsoletos,
    [switch]$Simular,
    [switch]$ManterCompilacao,
    [switch]$SemLimpeza,
    [switch]$SemGit
)

$ErrorActionPreference = 'Stop'

# ---------------------------------------------------------------- pasta do projeto
if (-not $Projeto) {
    $Projeto = if ($PSScriptRoot) { $PSScriptRoot } else { (Get-Location).Path }
}
$Projeto = (Resolve-Path -LiteralPath $Projeto).Path
if (-not (Test-Path -LiteralPath (Join-Path $Projeto 'rust\app\Cargo.toml'))) {
    throw "Não parece a pasta do projeto (falta rust\app\Cargo.toml): $Projeto"
}

# ---------------------------------------------------------------- qual zip
if (-not $Zip) {
    # onde procurar: a pasta Downloads REAL do Windows (pode estar no OneDrive/outro disco), a pasta do projeto,
    # a pasta acima dela e a Área de Trabalho
    $pastasBusca = [System.Collections.Generic.List[string]]::new()
    try {
        $dl = (New-Object -ComObject Shell.Application).Namespace('shell:Downloads').Self.Path
        if ($dl) { $pastasBusca.Add($dl) }
    } catch { }
    foreach ($p in @((Join-Path $HOME 'Downloads'), $Projeto, (Split-Path -Parent $Projeto),
                     [Environment]::GetFolderPath('Desktop'))) {
        if ($p -and (Test-Path -LiteralPath $p) -and -not $pastasBusca.Contains($p)) { $pastasBusca.Add($p) }
    }
    $achado = $pastasBusca |
        ForEach-Object { Get-ChildItem -LiteralPath $_ -Filter '*.zip' -File -ErrorAction SilentlyContinue } |
        Where-Object { $_.Name -match 'autoclick' } |
        Sort-Object LastWriteTime -Descending | Select-Object -First 1
    if (-not $achado) {
        Write-Host 'Procurei zips com "autoclick" no nome em:' -ForegroundColor Yellow
        $pastasBusca | ForEach-Object { Write-Host "  $_" }
        throw 'Não achei o zip. Rode de novo com o caminho: .\atualizar.ps1 -Zip "C:\caminho\autoclick_0.13.7.zip"'
    }
    Write-Host "Zip encontrado: $($achado.FullName)  ($($achado.LastWriteTime))" -ForegroundColor DarkGray
    $Zip = $achado.FullName
}
$Zip = (Resolve-Path -LiteralPath $Zip).Path

# ---------------------------------------------------------------- o que nunca se mexe
$protegidosRaiz = @('.git', '.venv', 'jogos', 'botoes', 'gravacoes', 'logs', 'historico', 'erros', 'backup',
                    'build', 'dist', '_release', '_atualizacao', '__pycache__', '.pytest_cache')
$protegidosArq = @('autoclick_gui.json', 'botoes.json', 'gravacao.json', 'rotina.json', 'pistas_roblox.txt',
                   'previa_viva.png', 'autoclick_instalacao.txt')
$protegidosCaminho = @('legacy/autoclick/chave_publica.py', 'legacy/autoclick/servidor_padrao.py',
                       'autoclick/chave_publica.py', 'autoclick/servidor_padrao.py')
# O que era do Python e passou a viver em legacy/ (movido uma vez, preservando suas chaves e arquivos).
$paraLegacy = @('autoclick', 'autoclick_inteligente.py', 'autoclick.spec', 'construir_exe.bat', 'iniciar.bat',
                'iniciar.vbs', 'botoes.exemplo.json', 'tests', 'tools', 'pyproject.toml', 'uv.lock')

$script:protegerPublicacao = $false   # ligado quando o seu rust/app/publicacao.json já tem o endereço do site

function Test-Protegido([string]$rel) {
    $r = $rel -replace '\\', '/'
    if ($script:protegerPublicacao -and $r -eq 'rust/app/publicacao.json') { return $true }
    $partes = $r.Split('/')
    if ($partes -contains '__pycache__' -or $r.EndsWith('.pyc')) { return $true }
    if ($partes[0] -in $protegidosRaiz) { return $true }
    if ($partes.Count -eq 1 -and $partes[0] -in $protegidosArq) { return $true }
    return ($r -in $protegidosCaminho)
}

# ---------------------------------------------------------------- limpeza do que não vai para o repositório
# Linhas que precisam estar no .gitignore (compilação do Rust/Tauri e lixo de teste).
$linhasGitignore = @(
    '# Compilação (Rust/Tauri)', '/rust/target/', '**/target/', '/rust/app/gen/schemas/', '*.pdb', '*.rlib', '*.rmeta',
    '# Python', '__pycache__/', '*.pyc', '.pytest_cache/', '.venv/',
    '# Gerados por testes e publicação', '/_release/', '/_release_rust/', '/_atualizacao/'
)
# Pastas de compilação que podem ser apagadas do disco (só aparecem se você rodou cargo build/run/test).
$pastasDeCompilacao = @('rust\target', 'rust\app\target', 'rust\core\target', 'rust\win\target', 'rust\xtask\target',
                        'rust\app\gen\schemas', '_release_rust')
# Padrões que não podem estar no índice do git (git rm --cached; os arquivos do disco não são tocados aqui).
$padroesFora = @('rust/target', ':(glob)rust/**/target/**', 'rust/app/gen/schemas', '_release_rust', ':(glob)**/*.pdb',
                 ':(glob)**/__pycache__/**', ':(glob)**/*.pyc')

function Get-TamanhoMB([string]$pasta) {
    try {
        $b = (Get-ChildItem -LiteralPath $pasta -Recurse -File -Force -ErrorAction SilentlyContinue | Measure-Object Length -Sum).Sum
        return [math]::Round(($b / 1MB), 1)
    } catch { return 0 }
}

function Invoke-Limpeza([string]$proj, [bool]$simular, [bool]$manter) {
    Write-Host ''
    Write-Host 'Limpeza (compilação e lixo que não vai para o git):' -ForegroundColor Cyan
    $nada = $true

    # 1) .gitignore: acrescenta só o que falta, sem mexer no que você já tem.
    $gi = Join-Path $proj '.gitignore'
    $atual = if (Test-Path -LiteralPath $gi) { @(Get-Content -LiteralPath $gi) } else { @() }
    $faltam = @($linhasGitignore | Where-Object { $_ -notlike '#*' -and ($atual -notcontains $_) })
    if ($faltam.Count -gt 0) {
        $nada = $false
        Write-Host "  + .gitignore: acrescentando $($faltam.Count) linha(s)"
        if (-not $simular) {
            $novo = @()
            $cabecalho = ''
            foreach ($l in $linhasGitignore) {
                if ($l -like '#*') { $cabecalho = $l; continue }
                if ($atual -notcontains $l) {
                    if ($cabecalho) { $novo += ''; $novo += $cabecalho; $cabecalho = '' }
                    $novo += $l
                }
            }
            Add-Content -LiteralPath $gi -Value $novo -Encoding utf8
        }
    }

    # 2) tira do índice do git o que já tinha sido versionado por engano
    if ((Get-Command git -ErrorAction SilentlyContinue) -and (Test-Path -LiteralPath (Join-Path $proj '.git'))) {
        foreach ($pad in $padroesFora) {
            $rastreados = @(git -C $proj ls-files -- $pad 2>$null)
            if ($rastreados.Count -gt 0) {
                $nada = $false
                Write-Host ("  - git: tirando {0} arquivo(s) de '{1}' do repositório (continuam no disco)" -f $rastreados.Count, $pad)
                if (-not $simular) { git -C $proj rm -r -q --cached -- $pad 2>$null | Out-Null }
            }
        }
    }

    # 3) apaga do disco as pastas de compilação
    if ($manter) {
        Write-Host '  (pasta target mantida por causa de -ManterCompilacao; ela fica só fora do git)' -ForegroundColor DarkGray
    } else {
        foreach ($rel in $pastasDeCompilacao) {
            $pasta = Join-Path $proj $rel
            if (-not (Test-Path -LiteralPath $pasta -PathType Container)) { continue }
            $nada = $false
            $mb = Get-TamanhoMB $pasta
            Write-Host ("  - apagando {0} ({1} MB)" -f $rel, $mb)
            if (-not $simular) {
                try { Remove-Item -LiteralPath $pasta -Recurse -Force -ErrorAction Stop }
                catch {
                    # caminhos muito longos do Windows: o cmd aguenta
                    cmd /c rd /s /q "`"$pasta`"" 2>$null
                    if (Test-Path -LiteralPath $pasta) { Write-Warning "Não consegui apagar $rel (algum programa está usando? feche o app compilado e tente de novo)." }
                }
            }
        }
    }
    if ($nada) { Write-Host '  nada a limpar.' -ForegroundColor DarkGray }
}

function Invoke-MigracaoLegacy([string]$proj, [bool]$simular) {
    $pend = @($paraLegacy | Where-Object { Test-Path -LiteralPath (Join-Path $proj $_) })
    if ($pend.Count -eq 0) { return }
    Write-Host ''
    Write-Host 'Python para legacy/ (uma vez só):' -ForegroundColor Cyan
    $dest = Join-Path $proj 'legacy'
    foreach ($nome in $pend) {
        $de = Join-Path $proj $nome
        $para = Join-Path $dest $nome
        if (Test-Path -LiteralPath $para) {
            Write-Warning "  legacy\$nome já existe; deixei '$nome' na raiz (veja e apague a cópia que sobrar)."
            continue
        }
        Write-Host "  > $nome  ->  legacy\$nome"
        if (-not $simular) {
            $null = New-Item -ItemType Directory -Force -Path $dest
            Move-Item -LiteralPath $de -Destination $para
        }
    }
}

# rust/app/publicacao.json guarda a chave pública e o endereço do site de atualização (no lugar dos .py do Python).
# Se o endereço ainda está vazio, vem uma vez só do servidor_padrao.py que você já tinha.
function Get-ValorJson([string]$arq, [string]$nome) {
    if (-not (Test-Path -LiteralPath $arq)) { return '' }
    try { $v = (Get-Content -LiteralPath $arq -Raw -Encoding UTF8 | ConvertFrom-Json).$nome } catch { return '' }
    if ($null -eq $v) { return '' }
    return ([string]$v).Trim()
}

function Invoke-PublicacaoJson([string]$proj, [bool]$simular) {
    $arq = Join-Path $proj 'rust/app/publicacao.json'
    if (-not (Test-Path -LiteralPath $arq)) { return }
    if ((Get-ValorJson $arq 'servidor_url') -ne '') { return }
    foreach ($py in 'legacy/autoclick/servidor_padrao.py', 'autoclick/servidor_padrao.py') {
        $f = Join-Path $proj $py
        if (-not (Test-Path -LiteralPath $f)) { continue }
        $m = [regex]::Match((Get-Content -LiteralPath $f -Raw -Encoding UTF8), 'URL_PADRAO\s*=\s*["'']([^"'']+)["'']')
        if (-not $m.Success) { continue }
        $url = $m.Groups[1].Value.Trim().TrimEnd('/')
        Write-Host ''
        Write-Host "publicacao.json: endereço do site = $url (vindo de $py, uma vez só)" -ForegroundColor Cyan
        if (-not $simular) {
            $o = Get-Content -LiteralPath $arq -Raw -Encoding UTF8 | ConvertFrom-Json
            $o.servidor_url = $url
            [IO.File]::WriteAllText($arq, (($o | ConvertTo-Json) + "`n"), (New-Object Text.UTF8Encoding($false)))
        }
        return
    }
    Write-Warning 'rust/app/publicacao.json está sem servidor_url e não achei servidor_padrao.py: o atualizador do programa fica desativado até você preencher.'
}

function Invoke-Publicacao([string]$proj, [string]$versao) {
    # git add -A ; git commit -m "<versão>" ; git push origin main  (a tag fica para você, depois do CI verde)
    if (-not (Get-Command git -ErrorAction SilentlyContinue)) { throw 'git não encontrado no PATH.' }
    if (-not (Test-Path -LiteralPath (Join-Path $proj '.git'))) { throw "Esta pasta não é um repositório git: $proj" }
    Write-Host ''
    Write-Host 'git:' -ForegroundColor Cyan
    Write-Host '  git add -A'
    git -C $proj add -A
    if ($LASTEXITCODE -ne 0) { throw "git add falhou (código $LASTEXITCODE)." }
    git -C $proj diff --cached --quiet
    if ($LASTEXITCODE -eq 0) {
        Write-Host '  nada novo para commitar (a árvore já estava igual ao último commit).' -ForegroundColor Yellow
    } else {
        Write-Host "  git commit -m `"$versao`""
        git -C $proj commit -m $versao
        if ($LASTEXITCODE -ne 0) { throw "git commit falhou (código $LASTEXITCODE)." }
    }
    Write-Host '  git push origin main'
    git -C $proj push origin main
    if ($LASTEXITCODE -ne 0) { throw "git push falhou (código $LASTEXITCODE). Nada foi marcado com tag." }
}

function Get-VersaoDoProjeto([string]$pasta) {
    # A versão do projeto é a MAIOR entre o Python (pyproject.toml) e o Rust (rust/app/Cargo.toml):
    # as duas seguem a mesma linha de números e a tag v<versão> vale para a que estiver à frente.
    $achadas = @()
    foreach ($rel in @('legacy\pyproject.toml', 'pyproject.toml', 'rust\app\Cargo.toml')) {
        $arq = Join-Path $pasta $rel
        if (-not (Test-Path -LiteralPath $arq)) { continue }
        $m = Select-String -LiteralPath $arq -Pattern '^\s*version\s*=\s*"([^"]+)"' | Select-Object -First 1
        if ($m) { $achadas += $m.Matches[0].Groups[1].Value }
    }
    if (-not $achadas) { return '?' }
    return ($achadas | Sort-Object { [version]$_ } -Descending | Select-Object -First 1)
}

# ---------------------------------------------------------------- extrai para uma pasta temporária
$tmp = Join-Path ([IO.Path]::GetTempPath()) ('autoclick_zip_' + [guid]::NewGuid().ToString('N'))
try {
    Expand-Archive -LiteralPath $Zip -DestinationPath $tmp -Force

    # o zip pode ter uma pasta-embrulho; acha onde está o rust\app\Cargo.toml
    $marca = 'rust\app\Cargo.toml'
    $raiz = $null
    if (Test-Path -LiteralPath (Join-Path $tmp $marca)) {
        $raiz = $tmp
    } else {
        $sub = Get-ChildItem -LiteralPath $tmp -Directory |
            Where-Object { Test-Path -LiteralPath (Join-Path $_.FullName $marca) } | Select-Object -First 1
        if ($sub) { $raiz = $sub.FullName }
    }
    if (-not $raiz) { throw "O zip não parece ser do Autoclick (sem $marca): $Zip" }

    $vNova = Get-VersaoDoProjeto $raiz
    $vAtual = Get-VersaoDoProjeto $Projeto
    Write-Host ''
    Write-Host "Zip:      $Zip" -ForegroundColor Cyan
    Write-Host "Projeto:  $Projeto" -ForegroundColor Cyan
    Write-Host "Versão:   $vAtual  →  $vNova" -ForegroundColor Cyan
    try {
        if ([version]$vNova -lt [version]$vAtual) {
            Write-Warning "O zip ($vNova) é MAIS ANTIGO que o projeto ($vAtual)."
            if (-not $Simular) {
                $r = Read-Host 'Continuar mesmo assim? (s/N)'
                if ($r -notin @('s', 'S', 'y', 'Y')) { Write-Host 'Cancelado.'; return }
            }
        }
    } catch { }
    if ($Simular) { Write-Host '(simulação: nada será alterado)' -ForegroundColor Yellow }
    Write-Host ''

    # ------------------------------------------------------------ Python vai para legacy/ (antes de copiar)
    Invoke-MigracaoLegacy $Projeto ([bool]$Simular)

    # ------------------------------------------------------------ não sobrescrever o endereço do site que você já preencheu
    $script:protegerPublicacao = ((Get-ValorJson (Join-Path $Projeto 'rust/app/publicacao.json') 'servidor_url') -ne '')

    # ------------------------------------------------------------ copia
    $novos = 0; $alterados = 0; $iguais = 0; $falhas = 0
    $nomesNoZip = [System.Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
    foreach ($f in Get-ChildItem -LiteralPath $raiz -Recurse -File -Force) {
        $rel = [IO.Path]::GetRelativePath($raiz, $f.FullName)
        $null = $nomesNoZip.Add(($rel -replace '\\', '/'))
        if (Test-Protegido $rel) { continue }
        $dest = Join-Path $Projeto $rel
        if (Test-Path -LiteralPath $dest) {
            $h1 = (Get-FileHash -LiteralPath $dest -Algorithm SHA256).Hash
            $h2 = (Get-FileHash -LiteralPath $f.FullName -Algorithm SHA256).Hash
            if ($h1 -eq $h2) { $iguais++; continue }
            $alterados++; $marca = '~'
        } else {
            $novos++; $marca = '+'
        }
        Write-Host "  $marca $rel"
        if (-not $Simular) {
            try {
                $null = New-Item -ItemType Directory -Force -Path (Split-Path -Parent $dest)
                Copy-Item -LiteralPath $f.FullName -Destination $dest -Force
            } catch {
                $falhas++
                Write-Warning "Não consegui copiar $rel : $($_.Exception.Message)"
            }
        }
    }

    Invoke-PublicacaoJson $Projeto ([bool]$Simular)

    # ------------------------------------------------------------ obsoletos
    $obsoletos = [System.Collections.Generic.List[string]]::new()
    # legacy/autoclick não entra no zip (só muda de lugar), então não é conferida aqui.
    foreach ($d in 'legacy\tests', 'legacy\tools', 'site', 'perfis', '.github') {
        $pasta = Join-Path $Projeto $d
        if (-not (Test-Path -LiteralPath $pasta -PathType Container)) { continue }
        foreach ($f in Get-ChildItem -LiteralPath $pasta -Recurse -File -Force) {
            $rel = [IO.Path]::GetRelativePath($Projeto, $f.FullName)
            if (Test-Protegido $rel) { continue }
            if (-not $nomesNoZip.Contains(($rel -replace '\\', '/'))) { $obsoletos.Add($rel) }
        }
    }
    if ($obsoletos.Count -gt 0) {
        Write-Host ''
        if ($RemoverObsoletos) {
            Write-Host 'Removendo arquivos que não existem mais no zip:' -ForegroundColor Yellow
        } else {
            Write-Host 'Arquivos que não estão mais no zip (use -RemoverObsoletos para apagar):' -ForegroundColor Yellow
        }
        foreach ($rel in $obsoletos) {
            Write-Host "  - $rel"
            if ($RemoverObsoletos -and -not $Simular) {
                Remove-Item -LiteralPath (Join-Path $Projeto $rel) -Force
            }
        }
    }

    # ------------------------------------------------------------ resumo
    Write-Host ''
    Write-Host ("Novos: {0} · alterados: {1} · iguais: {2} · obsoletos: {3}" -f $novos, $alterados, $iguais, $obsoletos.Count) -ForegroundColor Green
    if ($falhas -gt 0) { Write-Warning "$falhas arquivo(s) não puderam ser copiados (veja os avisos acima)." }
    if (-not $SemLimpeza) { Invoke-Limpeza $Projeto ([bool]$Simular) ([bool]$ManterCompilacao) }
    if ($Simular) {
        if (-not $SemGit) { Write-Host "(simulação) rodaria: git add -A ; git commit -m `"$vNova`" ; git push origin main" -ForegroundColor Yellow }
        return
    }

    if (-not $SemGit) {
        Invoke-Publicacao $Projeto $vNova
    } elseif (Get-Command git -ErrorAction SilentlyContinue) {
        Write-Host ''
        Write-Host 'git status:' -ForegroundColor Cyan
        git -C $Projeto status --short
    }
    Write-Host ''
    Write-Host 'Falta só a tag (rode quando o CI ficar verde):' -ForegroundColor Cyan
    Write-Host "  git tag v$vNova ; git push origin v$vNova"
}
catch {
    # Mostra o erro aqui para a janela não fechar antes de você lê-lo.
    Write-Host ''
    Write-Host ("ERRO: {0}" -f $_.Exception.Message) -ForegroundColor Red
    if ($_.InvocationInfo.PositionMessage) { Write-Host $_.InvocationInfo.PositionMessage -ForegroundColor DarkRed }
}
finally {
    Remove-Item -LiteralPath $tmp -Recurse -Force -ErrorAction SilentlyContinue
    # Vale também para erro e para -Simular (return): a janela só fecha quando você mandar.
    Write-Host ''
    Read-Host "Pressione Enter para sair"
}
