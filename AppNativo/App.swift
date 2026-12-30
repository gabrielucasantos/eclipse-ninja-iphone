import AVFoundation
import Metal
import Network
import os
import QuartzCore
import Security
import UIKit
import UserNotifications

/// Texto vindo do motor; nil quando ele devolve nulo.
private func texto(_ ponteiro: UnsafeMutablePointer<CChar>?) -> String? {
    guard let ponteiro else { return nil }
    defer { en_liberar(ponteiro) }
    return String(cString: ponteiro)
}

private func mb(_ bytes: UInt64) -> Int { Int(bytes / 1_048_576) }

private let pastaDoJogo = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
    .appendingPathComponent("jogo", isDirectory: true)

/// Abre o compartilhar do iOS com o relatório.
private func enviarRelatorio(de tela: UIViewController) {
    guard let arquivo = try? Relatorio.escrever(em: FileManager.default.temporaryDirectory) else { return }
    let envio = UIActivityViewController(activityItems: [arquivo], applicationActivities: nil)
    envio.popoverPresentationController?.sourceView = tela.view
    tela.present(envio, animated: true)
}

/// Vai no nome dos arquivos que o app gera, para saber de que versão são.
private let numeroDaBuild = Bundle.main.infoDictionary?["CFBundleVersion"] as? String ?? "0"

// MARK: - Relatório

/// Quando esta execução do app começou.
private var aberturaDoApp = Date()

/// Junta em um texto só a medição da última partida e os erros. Nada disso tem a senha.
enum Relatorio {
    static func escrever(em pasta: URL) throws -> URL {
        let arquivo = pasta.appendingPathComponent("relatorio-eclipse-build\(numeroDaBuild).txt")
        try montar().write(to: arquivo, atomically: true, encoding: .utf8)
        return arquivo
    }

    private static func montar() -> String {
        let app = Bundle.main.infoDictionary ?? [:]
        let versao = "\(app["CFBundleShortVersionString"] ?? "?") (build \(numeroDaBuild))"
        var partes = ["""
        RELATÓRIO DO ECLIPSE NINJA
        Gerado em \(data(Date()))
        App \(versao) · \(aparelho()) · iOS \(UIDevice.current.systemVersion)
        """]
        if let r = Medicao.anterior(pastaDoJogo.appendingPathComponent("medicao.json")) {
            partes += [resumo(r), porMinuto(r), finais(r), pausas(r)]
        } else {
            partes.append(secao("ÚLTIMA PARTIDA", "Nenhuma partida medida nesta versão."))
        }
        partes.append(secao("ERROS DA ÚLTIMA PARTIDA", erros(registroDaUltimaPartida())))
        return partes.joined(separator: "\n\n") + "\n"
    }

    /// O registro recomeça a cada vez que o app abre: se a última partida foi antes disso, está no anterior.
    private static func registroDaUltimaPartida() -> String {
        guard let r = Medicao.anterior(pastaDoJogo.appendingPathComponent("medicao.json")) else { return "registro.txt" }
        return r.inicio >= aberturaDoApp ? "registro.txt" : "registro-anterior.txt"
    }

    private static func finais(_ r: Medicao.Resumo) -> String {
        let nomes = ["segundo", "memória", "motor", "imagens", "livre", "temporárias", "guardadas", "pontos", "placa",
                     "gráficos", "comprimida", "malloc em uso", "malloc reservada", "criadas", "envios"]
        return secao("MEMÓRIA NOS SEGUNDOS FINAIS (em MB)", tabela(nomes, r.finais ?? []) ?? "Sem dados.")
    }

    private static func resumo(_ r: Medicao.Resumo) -> String {
        let segundos = max(r.minutos * 60, 1)
        let lentos = Int((r.segundosLentos / segundos * 100).rounded())
        let fim = r.terminouBem ? "saiu normalmente" : "o app fechou ou foi fechado com o jogo aberto"
        return secao("ÚLTIMA PARTIDA", """
        Começo: \(data(r.inicio))
        Duração: \(um(r.minutos)) min (mais \(um(r.minutosNoFundo)) min em segundo plano)
        Fim: \(fim)
        Fluidez: \(um(r.quadrosPorSegundo)) quadros por segundo, de 30; lento em \(lentos)% do tempo
        Travadas de mais de meio segundo: \(r.pausas.count); a pior, \(r.piorPausa) ms
        Memória: \(r.memoria) MB no fim, \(r.pico) MB no máximo, \(r.livre) MB livres; \(r.avisosDoIOS) avisos do iOS
        Motor: \(r.motor) MB; imagens: \(r.imagens) MB
        Tempo gasto: lógica \(r.logica) ms, desenho \(r.desenho) ms, limpeza \(r.limpeza) ms
        Arquivos: \(r.baixados) da internet, \(r.doAparelho) do aparelho
        Rede: \(r.rede)
        Som: \(r.som)
        Altura desenhada: \(r.pontos) pontos
        """)
    }

    private static func porMinuto(_ r: Medicao.Resumo) -> String {
        let nomes = r.colunas.components(separatedBy: ", ")
        return secao("MINUTO A MINUTO (tempos em ms)", tabela(nomes, r.porMinuto) ?? "Menos de um minuto de jogo.")
    }

    private static func pausas(_ r: Medicao.Resumo) -> String {
        let nomes = ["segundo", "duração", "limpeza", "lógica", "desenho"]
        return secao("TRAVADAS DE MAIS DE MEIO SEGUNDO (em ms)", tabela(nomes, r.pausas) ?? "Nenhuma.")
    }

    private static func tabela(_ nomes: [String], _ linhas: [[Int]]) -> String? {
        guard !linhas.isEmpty else { return nil }
        let textos = [nomes] + linhas.map { $0.map(String.init) }
        let larguras = nomes.indices.map { coluna in
            textos.map { coluna < $0.count ? $0[coluna].count : 0 }.max() ?? 0
        }
        return textos.map { linha in
            zip(linha, larguras).map { String(repeating: " ", count: $1 - $0.count) + $0 }.joined(separator: "  ")
        }.joined(separator: "\n")
    }

    private static func erros(_ nome: String) -> String {
        /// Com um erro que se repete muito, o começo e o fim bastam.
        let limite = 100_000
        let arquivo = pastaDoJogo.appendingPathComponent(nome)
        guard let dados = try? Data(contentsOf: arquivo), !dados.isEmpty else { return "Nenhum." }
        let texto = String(decoding: dados, as: UTF8.self)
        guard texto.count > 2 * limite else { return texto.trimmingCharacters(in: .whitespacesAndNewlines) }
        return "\(texto.prefix(limite))\n[... parte do meio cortada ...]\n\(texto.suffix(limite))"
    }

    private static func secao(_ titulo: String, _ conteudo: String) -> String { "== \(titulo) ==\n\(conteudo)" }

    private static func um(_ numero: Double) -> String { String(format: "%.1f", numero) }

    private static func data(_ data: Date) -> String {
        let formato = DateFormatter()
        formato.locale = Locale(identifier: "pt_BR")
        formato.dateFormat = "dd/MM/yyyy HH:mm:ss"
        return formato.string(from: data)
    }

    /// O modelo, como "iPhone16,2"; não o nome que a pessoa deu ao aparelho.
    private static func aparelho() -> String {
        var sistema = utsname()
        uname(&sistema)
        return withUnsafeBytes(of: &sistema.machine) { String(decoding: $0.prefix { $0 != 0 }, as: UTF8.self) }
    }
}

// MARK: - Rede

/// Baixa os arquivos pela rede do iOS, que usa os mesmos protocolos do Safari (HTTP/2 e HTTP/3) e uma conexão só.
final class Rede: NSObject, URLSessionDataDelegate {
    static let unica = Rede()

    private let trava = NSLock()
    private var alcas: [Int: UnsafeMutableRawPointer] = [:]
    private var protocolos: [String: Int] = [:]
    private var bytes = 0.0
    private var segundos = 0.0
    private let monitor = NWPathMonitor()
    private lazy var sessao: URLSession = {
        let config = URLSessionConfiguration.default
        config.urlCache = nil // o app já guarda os arquivos
        config.httpCookieStorage = nil
        config.timeoutIntervalForRequest = 30
        config.httpAdditionalHeaders = ["User-Agent": "EclipseNinja/2.0", "Accept-Encoding": "identity"]
        let fila = OperationQueue()
        fila.maxConcurrentOperationCount = 1
        return URLSession(configuration: config, delegate: self, delegateQueue: fila)
    }()

    func iniciar() {
        // Criada já aqui: dois primeiros pedidos ao mesmo tempo criariam duas sessões, com tarefas de número
        // repetido, e um dos arquivos nunca chegaria.
        _ = sessao
        monitor.start(queue: .global(qos: .utility))
        en_usar_rede { endereco, inicio, alca in
            guard let endereco, let alca else { return }
            Rede.unica.pedir(String(cString: endereco), inicio, alca)
        }
    }

    /// Wi-Fi sem limite: só nele o app baixa por conta própria.
    var semLimite: Bool { monitor.currentPath.status == .satisfied && !monitor.currentPath.isExpensive && !monitor.currentPath.isConstrained }

    var resumo: String {
        trava.lock()
        defer { trava.unlock() }
        guard segundos > 0 else { return "sem downloads" }
        let nomes = protocolos.sorted { $0.value > $1.value }.map { "\($0.key) (\($0.value))" }.joined(separator: ", ")
        return "\(nomes), \(Int(bytes / 1000 / segundos)) KB/s por arquivo"
    }

    private func pedir(_ endereco: String, _ inicio: UInt64, _ alca: UnsafeMutableRawPointer) {
        guard let url = URL(string: endereco) else {
            en_rede_fim(alca, "Endereço inválido")
            return
        }
        var pedido = URLRequest(url: url)
        if inicio > 0 { pedido.setValue("bytes=\(inicio)-", forHTTPHeaderField: "Range") }
        let tarefa = sessao.dataTask(with: pedido)
        trava.lock()
        alcas[tarefa.taskIdentifier] = alca
        trava.unlock()
        tarefa.resume()
    }

    private func alca(_ tarefa: URLSessionTask) -> UnsafeMutableRawPointer? {
        trava.lock()
        defer { trava.unlock() }
        return alcas[tarefa.taskIdentifier]
    }

    func urlSession(_ session: URLSession, dataTask: URLSessionDataTask, didReceive response: URLResponse,
                    completionHandler: @escaping (URLSession.ResponseDisposition) -> Void) {
        guard let alca = alca(dataTask), let resposta = response as? HTTPURLResponse else {
            completionHandler(.cancel)
            return
        }
        // "bytes 100-999/1000" -> 100
        let faixa = resposta.value(forHTTPHeaderField: "Content-Range")?.dropFirst(6).prefix { $0.isNumber } ?? ""
        completionHandler(en_rede_resposta(alca, UInt16(resposta.statusCode), UInt64(faixa) ?? 0) ? .allow : .cancel)
    }

    func urlSession(_ session: URLSession, dataTask: URLSessionDataTask, didReceive data: Data) {
        guard let alca = alca(dataTask) else { return }
        var querem = true
        for regiao in data.regions where querem {
            regiao.withUnsafeBytes { bloco in
                if let inicio = bloco.bindMemory(to: UInt8.self).baseAddress { querem = en_rede_dados(alca, inicio, bloco.count) }
            }
        }
        if !querem { dataTask.cancel() }
    }

    // O iOS não segue redirecionamento sozinho: o site não usa, e o arquivo é conferido pelo sha256 de todo jeito.
    func urlSession(_ session: URLSession, task: URLSessionTask, willPerformHTTPRedirection response: HTTPURLResponse,
                    newRequest request: URLRequest, completionHandler: @escaping (URLRequest?) -> Void) {
        completionHandler(nil)
    }

    func urlSession(_ session: URLSession, task: URLSessionTask, didFinishCollecting metrics: URLSessionTaskMetrics) {
        guard let ultima = metrics.transactionMetrics.last else { return }
        trava.lock()
        protocolos[ultima.networkProtocolName ?? "?", default: 0] += 1
        bytes += Double(ultima.countOfResponseBodyBytesReceived)
        segundos += metrics.taskInterval.duration
        trava.unlock()
    }

    func urlSession(_ session: URLSession, task: URLSessionTask, didCompleteWithError error: Error?) {
        trava.lock()
        let alca = alcas.removeValue(forKey: task.taskIdentifier)
        trava.unlock()
        guard let alca else { return }
        if let error { en_rede_fim(alca, error.localizedDescription) } else { en_rede_fim(alca, nil) }
    }
}

// MARK: - Medição

/// Guarda os números da partida em arquivo a cada 10 s. Se o iOS fechar o app, eles aparecem na volta.
final class Medicao {
    struct Resumo: Codable {
        var inicio = Date()
        var minutos = 0.0
        var memoria = 0
        var pico = 0
        var livre = 0
        var motor = 0
        var imagens = 0
        var quadrosPorSegundo = 0.0
        var piorPausa = 0
        var baixados: UInt64 = 0
        var doAparelho: UInt64 = 0
        var avisosDoIOS = 0
        /// Segundos abaixo de 25 quadros, e o tempo gasto em cada parte, em milissegundos.
        var segundosLentos = 0.0
        var logica: UInt64 = 0
        var desenho: UInt64 = 0
        var limpeza: UInt64 = 0
        var pontos: UInt32 = 0
        var minutosNoFundo = 0.0
        /// Uma linha por minuto, para ver o que muda ao longo da partida. As partes estão em milissegundos.
        var colunas = "minuto, segundos, quadros, lógica, desenho, limpeza, trocas ms, eventos ms, fora da tela ms, "
            + "coleta ms, trocas, fora da tela, memória MB, motor MB, imagens MB, pior pausa ms, em luta, acordadas, "
            + "temporárias MB, guardadas MB, pontos"
        var porMinuto: [[Int]] = []
        /// Pausas de mais de meio segundo: segundo da partida, duração, e quanto dela foi limpeza, lógica e desenho.
        var pausas: [[Int]] = []
        /// Os últimos segundos, um por linha: segundo da partida; memória, motor, imagens, livre, temporárias (o
        /// máximo daquele segundo) e guardadas, em MB; a altura desenhada; e tudo o que a placa de vídeo ocupa, em MB.
        /// Depois, para achar o que não é do motor nem da placa: o que o iOS cobra de gráficos e o que ele comprimiu;
        /// o que o app pediu ao malloc e o que o malloc segura; e as imagens criadas naquele segundo.
        /// Por fim, quantos envios à placa houve naquele segundo: cada um ocupa memória que só aparece em gráficos.
        /// Opcional porque as medições das versões anteriores não têm isto.
        var finais: [[Int]]? = []
        var terminouBem = false
        var rede = ""
        var som = ""
    }

    private(set) var resumo = Resumo()
    private let arquivo: URL
    private var ultimo = CACurrentMediaTime()
    private var ativo = 0.0
    private var criadasAntes = en_imagens_criadas()
    private var enviosAntes = en_envios()
    private var proxima = 0.0
    private var segundo = (tempo: 0.0, quadros: UInt64(0))
    private var saiu: Double?
    private var minuto = (comeco: 0.0, piorPausa: 0, temporarias: 0, numeros: en_numeros())
    private var antesDoQuadro = en_numeros()
    private var inicioDosNumeros = en_numeros()

    init(arquivo: URL) { self.arquivo = arquivo }

    static func anterior(_ arquivo: URL) -> Resumo? {
        (try? Data(contentsOf: arquivo)).flatMap { try? JSONDecoder().decode(Resumo.self, from: $0) }
    }

    private static let placa = MTLCreateSystemDefaultDevice()

    /// Memória que o iOS cobra do app.
    private static func emUso() -> UInt64 { contaDoIOS()?.phys_footprint ?? 0 }

    private static func contaDoIOS() -> task_vm_info_data_t? {
        var info = task_vm_info_data_t()
        var tamanho = mach_msg_type_number_t(MemoryLayout<task_vm_info_data_t>.size / MemoryLayout<natural_t>.size)
        let certo = withUnsafeMutablePointer(to: &info) {
            $0.withMemoryRebound(to: integer_t.self, capacity: Int(tamanho)) {
                task_info(mach_task_self_, task_flavor_t(TASK_VM_INFO), $0, &tamanho)
            }
        }
        return certo == KERN_SUCCESS ? info : nil
    }

    func quadro() {
        let agora = CACurrentMediaTime()
        let passou = agora - ultimo
        ultimo = agora
        ativo += passou
        // A pausa de abertura não conta como engasgo.
        if ativo > 5 { resumo.piorPausa = max(resumo.piorPausa, Int(passou * 1000)) }
        anotar(pausa: Int(passou * 1000))
        segundo.tempo += passou
        if segundo.tempo >= 1 {
            let quadros = en_numeros().quadros
            if ativo > 5, Double(quadros - segundo.quadros) < 25 * segundo.tempo { resumo.segundosLentos += segundo.tempo }
            segundo = (0, quadros)
            anotarMemoria()
        }
        if ativo >= proxima {
            // Perto do limite, o app pode fechar a qualquer momento: o que não foi gravado se perde.
            proxima = ativo + (mb(UInt64(os_proc_available_memory())) < 1500 ? 1 : 10)
            salvar()
        }
    }

    private func anotarMemoria() {
        let numeros = en_numeros()
        let livre = mb(UInt64(os_proc_available_memory()))
        let conta = Self.contaDoIOS()
        var doMalloc = malloc_statistics_t()
        malloc_zone_statistics(nil, &doMalloc)
        let criadas = en_imagens_criadas()
        let envios = en_envios()
        var finais = resumo.finais ?? []
        let temporarias = mb(en_pico_das_temporarias())
        minuto.temporarias = max(minuto.temporarias, temporarias)
        finais.append([
            Int(ativo), mb(conta?.phys_footprint ?? 0), mb(numeros.motor), mb(numeros.imagens), livre,
            temporarias, mb(numeros.guardadas), Int(numeros.pontos),
            mb(UInt64(Self.placa?.currentAllocatedSize ?? 0)),
            mb(UInt64(max(0, conta?.ledger_tag_graphics_footprint ?? 0))), mb(UInt64(conta?.compressed ?? 0)),
            mb(UInt64(doMalloc.size_in_use)), mb(UInt64(doMalloc.size_allocated)), mb(criadas - criadasAntes),
            Int(envios - enviosAntes),
        ])
        criadasAntes = criadas
        enviosAntes = envios
        resumo.finais = Array(finais.suffix(60))
        resumo.pico = max(resumo.pico, mb(Self.emUso()))
    }

    private func anotar(pausa: Int) {
        let agora = en_numeros()
        defer { antesDoQuadro = agora }
        let desde = { (parte: KeyPath<Numeros, UInt64>, antes: Numeros) -> Int in
            Int(agora[keyPath: parte]) - Int(antes[keyPath: parte])
        }
        minuto.piorPausa = max(minuto.piorPausa, pausa)
        if ativo > 5, pausa > 500, resumo.pausas.count < 200 {
            let partes = [\Numeros.limpeza, \.logica, \.desenho].map { desde($0, antesDoQuadro) }
            resumo.pausas.append([Int(ativo), pausa] + partes)
        }
        guard ativo - minuto.comeco >= 60 else { return }
        let partes: [KeyPath<Numeros, UInt64>] = [
            \.quadros, \.logica, \.desenho, \.limpeza, \.trocas_ms, \.eventos_ms, \.fora_da_tela_ms, \.coleta_ms, \.trocas,
        ]
        var linha = [Int(ativo / 60), Int(ativo - minuto.comeco)]
        linha += partes.map { desde($0, minuto.numeros) }
        linha += [Int(agora.fora_da_tela), mb(Self.emUso()), mb(agora.motor), mb(agora.imagens)]
        linha += [minuto.piorPausa, agora.em_luta ? 1 : 0, Int(agora.acordadas)]
        linha += [minuto.temporarias, mb(agora.guardadas), Int(agora.pontos)]
        resumo.porMinuto.append(linha)
        minuto = (ativo, 0, 0, agora)
    }

    func foiParaOFundo() {
        saiu = CACurrentMediaTime()
        salvar()
    }

    func voltou() {
        ultimo = CACurrentMediaTime()
        if let saiu { resumo.minutosNoFundo += (ultimo - saiu) / 60 }
        saiu = nil
    }

    func aviso() {
        resumo.avisosDoIOS += 1
        en_limpar()
        salvar()
    }

    func terminou() {
        resumo.terminouBem = true
        salvar()
    }

    func salvar() {
        let numeros = en_numeros()
        resumo.minutos = ativo / 60
        resumo.memoria = mb(Self.emUso())
        resumo.pico = max(resumo.pico, resumo.memoria)
        resumo.livre = mb(UInt64(os_proc_available_memory()))
        resumo.motor = mb(numeros.motor)
        resumo.imagens = mb(numeros.imagens)
        if ativo > 0, numeros.quadros > 0 { resumo.quadrosPorSegundo = Double(numeros.quadros) / ativo }
        resumo.baixados = numeros.baixados - inicioDosNumeros.baixados
        resumo.doAparelho = numeros.do_aparelho - inicioDosNumeros.do_aparelho
        resumo.logica = numeros.logica
        resumo.desenho = numeros.desenho
        resumo.limpeza = numeros.limpeza - inicioDosNumeros.limpeza
        resumo.pontos = numeros.pontos
        resumo.rede = Rede.unica.resumo
        resumo.som = "\(Som.situacao), \(numeros.som_segundos) s tocados, volume máximo \(numeros.som_pico / 10)%"
        if let dados = try? JSONEncoder().encode(resumo) { try? dados.write(to: arquivo, options: .atomic) }
        // A prova automática guarda o relatório, para conferir como ele sai.
        if ProcessInfo.processInfo.environment["EN_PROVA"] != nil { _ = try? Relatorio.escrever(em: pastaDoJogo) }
    }
}

// MARK: - Som

final class Som {
    private(set) static var situacao = "desligado"
    private static let capacidade = 8192
    private let motor = AVAudioEngine()
    private let mistura = UnsafeMutablePointer<Float>.allocate(capacity: Som.capacidade * 2)

    init() {
        let formato = AVAudioFormat(standardFormatWithSampleRate: 44100, channels: 2)!
        let mistura = mistura
        let fonte = AVAudioSourceNode(format: formato) { _, _, quadros, saida in
            // O motor mistura esquerda e direita alternadas; o iOS quer cada lado em um bloco.
            let quantos = min(Int(quadros), Som.capacidade)
            en_som(mistura, quantos * 2)
            for (canal, bloco) in UnsafeMutableAudioBufferListPointer(saida).enumerated() {
                guard let dados = bloco.mData?.assumingMemoryBound(to: Float.self) else { continue }
                for i in 0..<Int(quadros) { dados[i] = i < quantos ? mistura[i * 2 + min(canal, 1)] : 0 }
            }
            return noErr
        }
        motor.attach(fonte)
        motor.connect(fonte, to: motor.mainMixerNode, format: formato)
        let avisos = NotificationCenter.default
        // Fone ligado ou retirado, ou uma ligação que terminou: o som para sozinho e precisa ser religado.
        avisos.addObserver(self, selector: #selector(tocar), name: .AVAudioEngineConfigurationChange, object: motor)
        avisos.addObserver(self, selector: #selector(tocar), name: AVAudioSession.interruptionNotification, object: nil)
    }

    deinit {
        motor.stop()
        mistura.deallocate()
    }

    private var ligado = false

    @objc func tocar(_ aviso: Notification? = nil) {
        DispatchQueue.main.async { [self] in
            if aviso == nil { ligado = true }
            guard ligado else { return }
            do {
                // playback: toca mesmo com a chave de silêncio do iPhone ligada.
                try AVAudioSession.sharedInstance().setCategory(.playback, options: .mixWithOthers)
                try AVAudioSession.sharedInstance().setActive(true)
                if !motor.isRunning { try motor.start() }
                Som.situacao = "ligado"
            } catch {
                Som.situacao = "falhou (\((error as NSError).code))"
            }
        }
    }

    func parar() {
        ligado = false
        motor.pause()
    }
}

// MARK: - Tela do jogo

/// Desenha o jogo e recebe o toque e o teclado.
final class Palco: UIView, UIKeyInput {
    override class var layerClass: AnyClass { CAMetalLayer.self }
    override var canBecomeFirstResponder: Bool { true }

    /// Altura do palco do jogo: cabe a janela mais alta dele (747).
    private static let alturaDoPalco = 750.0
    /// Tamanho do palco que o jogo enxerga, e a altura em pontos reais da tela. O motor desenha com menos
    /// pontos quando falta memória.
    private(set) var tamanho = (largura: UInt32(1420), altura: UInt32(750), pontos: UInt32(0))
    private(set) var ultimoToque = CGPoint.zero
    private var dedo: UITouch?
    var aoFecharTeclado: () -> Void = {}
    var aoTocar: () -> Void = {}

    let hasText = true
    var autocorrectionType = UITextAutocorrectionType.no
    var autocapitalizationType = UITextAutocapitalizationType.none
    var spellCheckingType = UITextSpellCheckingType.no
    var smartQuotesType = UITextSmartQuotesType.no
    var smartDashesType = UITextSmartDashesType.no

    func medir() -> Bool {
        guard bounds.width > 0, bounds.height > 0 else { return false }
        let largura = max(1020, (Self.alturaDoPalco * bounds.width / bounds.height).rounded())
        let altura = (largura * bounds.height / bounds.width).rounded()
        let pontos = (bounds.height * (window?.screen.nativeScale ?? 1)).rounded()
        let novo = (largura: UInt32(largura), altura: UInt32(altura), pontos: UInt32(pontos))
        defer { tamanho = novo }
        return novo != tamanho
    }

    private func enviar(_ tipo: UInt32, _ toque: UITouch) {
        let ponto = toque.location(in: self)
        ultimoToque = ponto
        en_toque(tipo, ponto.x * Double(tamanho.largura) / bounds.width, ponto.y * Double(tamanho.altura) / bounds.height)
    }

    // Um dedo por vez, como o mouse que o jogo espera.
    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
        aoTocar()
        guard dedo == nil, let toque = touches.first else { return }
        dedo = toque
        enviar(0, toque)
    }

    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent?) {
        if let dedo, touches.contains(dedo) { enviar(1, dedo) }
    }

    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) {
        if let dedo, touches.contains(dedo) {
            enviar(2, dedo)
            self.dedo = nil
        }
    }

    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) { touchesEnded(touches, with: event) }

    func insertText(_ text: String) { en_escrever(text) }
    func deleteBackward() { en_apagar() }

    override func resignFirstResponder() -> Bool {
        aoFecharTeclado()
        return super.resignFirstResponder()
    }
}

final class JogoViewController: UIViewController {
    private let palco = Palco()
    private let som = Som()
    private let medicao: Medicao
    private var relogio: CADisplayLink?
    private var fundo: Timer?
    private var aberto = false
    private var fechado = false
    private var pausado = false
    private var recuo: NSLayoutConstraint!
    /// O motivo, se o jogo caiu, e se é para entrar de novo.
    private let aoSair: (String?, Bool) -> Void
    private let botaoDoMenu = UIButton(type: .system)
    private let memoria = Memoria(conta: UserDefaults.standard.string(forKey: "usuario").map {
        "\(UserDefaults.standard.integer(forKey: "servidor"))-\($0)"
    })
    private var recado: UILabel?

    init(medicao: URL, aoSair: @escaping (String?, Bool) -> Void) {
        self.medicao = Medicao(arquivo: medicao)
        self.aoSair = aoSair
        super.init(nibName: nil, bundle: nil)
    }

    required init?(coder: NSCoder) { fatalError("sem storyboard") }

    override var prefersStatusBarHidden: Bool { true }
    override var prefersHomeIndicatorAutoHidden: Bool { true }
    override var preferredScreenEdgesDeferringSystemGestures: UIRectEdge { .all }
    override var supportedInterfaceOrientations: UIInterfaceOrientationMask { .landscape }

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = .black
        palco.backgroundColor = .black
        palco.translatesAutoresizingMaskIntoConstraints = false
        palco.aoFecharTeclado = { en_fechar_teclado() }
        palco.aoTocar = { [weak self] in self?.tirarRecado() }
        view.addSubview(palco)

        let menu = botaoDoMenu
        menu.setTitle("☰", for: .normal)
        menu.titleLabel?.font = .systemFont(ofSize: 22)
        menu.tintColor = .white
        menu.alpha = 0.5
        menu.accessibilityLabel = "Menu"
        menu.addTarget(self, action: #selector(abrirMenu), for: .touchUpInside)
        menu.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(menu)
        memoria.aoMudarOAutocombate = { [weak menu] ligado in
            menu?.tintColor = ligado ? .systemGreen : .white
            menu?.alpha = ligado ? 0.9 : 0.5
        }

        recuo = palco.topAnchor.constraint(equalTo: view.topAnchor)
        NSLayoutConstraint.activate([
            recuo,
            palco.heightAnchor.constraint(equalTo: view.heightAnchor),
            palco.leadingAnchor.constraint(equalTo: view.safeAreaLayoutGuide.leadingAnchor),
            palco.trailingAnchor.constraint(equalTo: view.safeAreaLayoutGuide.trailingAnchor),
            menu.topAnchor.constraint(equalTo: view.topAnchor),
            menu.leadingAnchor.constraint(equalTo: view.leadingAnchor),
            menu.widthAnchor.constraint(equalToConstant: 44),
            menu.heightAnchor.constraint(equalToConstant: 44),
        ])

        let avisos = NotificationCenter.default
        avisos.addObserver(self, selector: #selector(irParaOFundo), name: UIApplication.willResignActiveNotification, object: nil)
        avisos.addObserver(self, selector: #selector(voltar), name: UIApplication.didBecomeActiveNotification, object: nil)
        avisos.addObserver(self, selector: #selector(faltaMemoria), name: UIApplication.didReceiveMemoryWarningNotification, object: nil)
        avisos.addObserver(self, selector: #selector(moverTeclado), name: UIResponder.keyboardWillChangeFrameNotification, object: nil)
    }

    override func viewDidLayoutSubviews() {
        super.viewDidLayoutSubviews()
        medirPalco()
    }

    private func medirPalco() {
        let mudou = palco.medir()
        if aberto, mudou { en_redimensionar(palco.tamanho.largura, palco.tamanho.altura, palco.tamanho.pontos) }
    }

    override func viewDidAppear(_ animated: Bool) {
        super.viewDidAppear(animated)
        guard !aberto, !fechado else { return }
        medirPalco()
        let camada = Unmanaged.passUnretained(palco.layer).toOpaque()
        if let erro = texto(en_abrir(camada, palco.tamanho.largura, palco.tamanho.altura, palco.tamanho.pontos)) {
            sair("O jogo não abriu: \(erro)")
            return
        }
        aberto = true
        som.tocar()
        if Rede.unica.semLimite { en_baixar_jogando() }
        UIApplication.shared.isIdleTimerDisabled = true
        let relogio = CADisplayLink(target: self, selector: #selector(quadro))
        // O jogo tem 30 quadros por segundo: em 120 Hz o iPhone esquentou mais.
        relogio.preferredFrameRateRange = CAFrameRateRange(minimum: 30, maximum: 60, preferred: 60)
        relogio.add(to: .main, forMode: .common)
        self.relogio = relogio
    }

    @objc private func quadro() {
        if let motivo = texto(en_quadro()) {
            sair(motivo)
            return
        }
        medicao.quadro()
        if memoria.autocombate, let aviso = texto(en_aviso()) {
            mostrarRecado(aviso)
        }
        let quer = en_teclado()
        if quer != palco.isFirstResponder {
            if quer { palco.becomeFirstResponder() } else { palco.resignFirstResponder() }
        }
    }

    /// Some sozinho em 5 segundos, ou no primeiro toque.
    private func mostrarRecado(_ texto: String) {
        tirarRecado()
        let recado = UILabel()
        recado.text = "  \(texto)  "
        recado.font = .systemFont(ofSize: 14, weight: .semibold)
        recado.textColor = .white
        recado.backgroundColor = UIColor(white: 0, alpha: 0.8)
        recado.layer.cornerRadius = 8
        recado.clipsToBounds = true
        recado.adjustsFontSizeToFitWidth = true
        recado.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(recado)
        NSLayoutConstraint.activate([
            recado.topAnchor.constraint(equalTo: view.topAnchor, constant: 10),
            recado.centerXAnchor.constraint(equalTo: view.centerXAnchor),
            recado.widthAnchor.constraint(lessThanOrEqualTo: view.widthAnchor, constant: -120),
            recado.heightAnchor.constraint(equalToConstant: 34),
        ])
        self.recado = recado
        DispatchQueue.main.asyncAfter(deadline: .now() + 5) { [weak self, weak recado] in
            if let recado, self?.recado === recado { self?.tirarRecado() }
        }
    }

    private func tirarRecado() {
        recado?.removeFromSuperview()
        recado = nil
    }

    /// Sobe o jogo só o necessário para o campo tocado não ficar atrás do teclado.
    @objc private func moverTeclado(_ aviso: Notification) {
        guard let quadro = aviso.userInfo?[UIResponder.keyboardFrameEndUserInfoKey] as? CGRect else { return }
        let topo = view.convert(quadro, from: nil).minY
        recuo.constant = topo < view.bounds.height ? min(0, topo - palco.ultimoToque.y - 40) : 0
        UIView.animate(withDuration: 0.2) { self.view.layoutIfNeeded() }
    }

    /// Fora da tela, o jogo só mantém a conversa com o servidor, por até uma hora. O iOS deixa o app rodando
    /// porque o som dele continua ligado, mudo.
    @objc private func irParaOFundo() {
        guard aberto, !pausado else { return }
        pausado = true
        relogio?.isPaused = true
        en_segundo_plano(true)
        medicao.foiParaOFundo()
        let limite = Date(timeIntervalSinceNow: 3600)
        fundo = Timer.scheduledTimer(withTimeInterval: 1, repeats: true) { [weak self] _ in
            guard let self else { return }
            if Date() > limite {
                pararOFundo()
                som.parar()
            } else if let motivo = texto(en_quadro()) {
                sair(motivo)
            }
        }
    }

    private func pararOFundo() {
        fundo?.invalidate()
        fundo = nil
    }

    @objc private func voltar() {
        guard aberto, pausado else { return }
        pausado = false
        pararOFundo()
        en_segundo_plano(false)
        medicao.voltou()
        som.tocar()
        relogio?.isPaused = false
    }

    @objc private func faltaMemoria() { if aberto { medicao.aviso() } }

    @objc private func abrirMenu() {
        medicao.salvar()
        let painel = PainelViewController(memoria: memoria) { [weak self] relogar in self?.sair(nil, relogar: relogar) }
        painel.modalPresentationStyle = .overFullScreen
        painel.modalTransitionStyle = .crossDissolve
        present(painel, animated: true)
    }

    /// Fecha o jogo e volta para a tela de entrada; com `relogar`, ela entra de novo na mesma conta.
    private func sair(_ motivo: String?, relogar: Bool = false) {
        guard !fechado else { return }
        fechado = true
        aberto = false
        pararOFundo()
        relogio?.invalidate()
        relogio = nil
        som.parar()
        medicao.terminou()
        palco.aoFecharTeclado = {}
        palco.resignFirstResponder()
        en_fechar()
        UIApplication.shared.isIdleTimerDisabled = false
        let aoSair = aoSair
        view.window?.rootViewController?.dismiss(animated: false) { aoSair(motivo, relogar) }
    }
}

// MARK: - Painel

/// As últimas comps montadas nesta conta, para mostrar na hora, até depois de fechar o jogo.
private final class Memoria {
    /// Vale até fechar o jogo: automação esquecida ligada de um dia para o outro seria um risco à toa.
    var autocombate = false {
        didSet {
            en_combate(autocombate)
            aoMudarOAutocombate(autocombate)
        }
    }
    var aoMudarOAutocombate: (Bool) -> Void = { _ in }
    private var prontas: [String: CompViewController.Resposta] = [:]
    /// Onde ficam para a próxima partida; nada nos exemplos da prova.
    private let pasta: URL?

    /// Cada conta tem a sua pasta: outra tem outros ninjas. Uma build nova monta de outro jeito, e não usa as da anterior.
    init(conta: String? = nil) {
        let todas = pastaDoJogo.deletingLastPathComponent().appendingPathComponent("comps", isDirectory: true)
        let desta = todas.appendingPathComponent(numeroDaBuild, isDirectory: true)
        pasta = conta?.addingPercentEncoding(withAllowedCharacters: .alphanumerics).map { desta.appendingPathComponent($0, isDirectory: true) }
        guard pasta != nil else { return }
        for outra in (try? FileManager.default.contentsOfDirectory(at: todas, includingPropertiesForKeys: nil)) ?? []
        where outra.lastPathComponent != numeroDaBuild {
            try? FileManager.default.removeItem(at: outra)
        }
    }

    /// `json` é a resposta como veio do motor, para o arquivo.
    func guardar(_ resposta: CompViewController.Resposta, em arquivo: String, json: String? = nil) {
        prontas[arquivo] = resposta
        guard let pasta, let json else { return }
        try? FileManager.default.createDirectory(at: pasta, withIntermediateDirectories: true)
        try? Data(json.utf8).write(to: pasta.appendingPathComponent(arquivo), options: .atomic)
    }

    func ultima(_ arquivo: String) -> CompViewController.Resposta? {
        if prontas[arquivo] == nil, let pasta, let dados = try? Data(contentsOf: pasta.appendingPathComponent(arquivo)),
           let resposta = try? JSONDecoder().decode(CompViewController.Resposta.self, from: dados) {
            prontas[arquivo] = resposta
        }
        return prontas[arquivo]
    }
}

/// A troca no jogo, com uma linha para cada parte. Cobre a tela: sair no meio esconderia um erro.
private final class QuadroDaTroca: UIView {
    struct Troca: Decodable {
        struct Parte: Decodable, Equatable { let nome, como, texto: String }
        let andamento, feito, erro, parou: String?
        let partes: [Parte]
    }

    private let titulo = PainelViewController.letra("", 18, .bold)
    private let motivo = PainelViewController.apagada("")
    private let lista = UIStackView()
    private let fechar = PainelViewController.botaoCheio("OK")
    private var partes: [Troca.Parte] = []

    init(em tela: UIView) {
        super.init(frame: tela.bounds)
        titulo.text = "Aplicando no jogo…"
        autoresizingMask = [.flexibleWidth, .flexibleHeight]
        backgroundColor = UIColor.black.withAlphaComponent(0.72)
        accessibilityViewIsModal = true
        motivo.textColor = .systemYellow
        motivo.numberOfLines = 0
        motivo.isHidden = true
        fechar.isHidden = true
        fechar.addAction(UIAction { [weak self] _ in self?.removeFromSuperview() }, for: .touchUpInside)
        lista.axis = .vertical
        lista.spacing = 7
        lista.translatesAutoresizingMaskIntoConstraints = false
        let rolagem = UIScrollView()
        rolagem.addSubview(lista)
        let caixa = Self.caixa([titulo, motivo, rolagem, fechar])
        addSubview(caixa)
        tela.addSubview(self)
        let conteudo = rolagem.contentLayoutGuide
        // Só rola se as linhas não couberem.
        let inteira = rolagem.heightAnchor.constraint(equalTo: lista.heightAnchor)
        inteira.priority = .init(700)
        NSLayoutConstraint.activate([
            inteira,
            lista.topAnchor.constraint(equalTo: conteudo.topAnchor),
            lista.bottomAnchor.constraint(equalTo: conteudo.bottomAnchor),
            lista.leadingAnchor.constraint(equalTo: conteudo.leadingAnchor),
            lista.trailingAnchor.constraint(equalTo: conteudo.trailingAnchor),
            lista.widthAnchor.constraint(equalTo: rolagem.frameLayoutGuide.widthAnchor),
            caixa.centerXAnchor.constraint(equalTo: centerXAnchor),
            caixa.centerYAnchor.constraint(equalTo: centerYAnchor),
            caixa.widthAnchor.constraint(equalToConstant: 540),
            caixa.topAnchor.constraint(greaterThanOrEqualTo: topAnchor, constant: 12),
        ])
    }

    required init?(coder: NSCoder) { return nil }

    static func caixa(_ partes: [UIView]) -> UIStackView {
        let caixa = UIStackView(arrangedSubviews: partes)
        caixa.axis = .vertical
        caixa.spacing = 10
        caixa.isLayoutMarginsRelativeArrangement = true
        caixa.directionalLayoutMargins = .init(top: 14, leading: 18, bottom: 14, trailing: 18)
        caixa.backgroundColor = Tinta.escuro
        caixa.layer.cornerRadius = 18
        caixa.layer.borderWidth = 1
        caixa.layer.borderColor = Cor.vermelho.cgColor
        caixa.translatesAutoresizingMaskIntoConstraints = false
        return caixa
    }

    func mostrar(_ troca: Troca) {
        if troca.partes != partes {
            partes = troca.partes
            lista.arrangedSubviews.forEach { $0.removeFromSuperview() }
            partes.forEach { lista.addArrangedSubview(Self.linha($0)) }
        }
        guard troca.andamento == nil else { return }
        let certo = partes.allSatisfy { $0.como == "certo" } && troca.parou == nil
        titulo.text = troca.erro != nil ? "Não deu para aplicar" : certo ? "Pronto" : "Terminou, mas confira"
        motivo.text = troca.parou
        motivo.isHidden = troca.parou == nil
        fechar.isHidden = false
        UIAccessibility.post(notification: .screenChanged, argument: titulo)
    }

    private static func linha(_ parte: Troca.Parte) -> UIView {
        /// Toda linha diz a situação na mesma coluna e na mesma cor do símbolo; o detalhe, se há, vem depois.
        let jeito: (simbolo: String, cor: UIColor, situacao: String)
        switch parte.como {
        case "certo": jeito = ("checkmark.circle.fill", .systemGreen, "Passou")
        case "andando": jeito = ("arrow.triangle.2.circlepath", Cor.viva, "Fazendo…")
        case "falhou": jeito = ("xmark.octagon.fill", .systemRed, "Falhou")
        case "confira": jeito = ("exclamationmark.triangle.fill", .systemYellow, "Atenção")
        case "faltou": jeito = ("minus.circle", .white, "Faltou")
        default: jeito = ("circle", Cor.apagada, "Na fila")
        }
        let figura = UIImageView(image: UIImage(systemName: jeito.simbolo))
        figura.tintColor = jeito.cor
        figura.contentMode = .scaleAspectFit
        let nome = PainelViewController.letra(parte.nome, 14, .semibold)
        let situacao = PainelViewController.letra(jeito.situacao, 13, .bold, jeito.cor)
        let texto = PainelViewController.apagada(parte.texto.isEmpty && parte.como == "confira" ? "Parou no meio: confira no jogo" : parte.texto)
        texto.numberOfLines = 0
        NSLayoutConstraint.activate([
            figura.widthAnchor.constraint(equalToConstant: 20),
            figura.heightAnchor.constraint(equalToConstant: 20),
            nome.widthAnchor.constraint(equalToConstant: 112),
            situacao.widthAnchor.constraint(equalToConstant: 68),
        ])
        let tudo = UIStackView(arrangedSubviews: [figura, nome, situacao, texto])
        tudo.spacing = 10
        tudo.alignment = .center
        return tudo
    }
}

/// Pergunta, põe no jogo a formação e, se o jogador quiser, o resto (nativo/src/aplicar.rs), e mostra em lista como vai.
private final class Aplicador {
    private weak var tela: UIViewController?
    private weak var quadro: QuadroDaTroca?
    private var espera: Timer?

    init(_ tela: UIViewController) { self.tela = tela }

    /// `patente` é a do Teste do Ápice; nada é a formação normal.
    func perguntar(_ sugestao: CompViewController.Sugestao, patente: Int?) {
        guard espera == nil, let time = sugestao.paraAplicar else { return }
        let quem = sugestao.ninjas.map { separar($0.nome).0 }.joined(separator: ", ")
        let resto = sugestao.paraOResto ?? ""
        let muda = patente == nil
            ? "“Tudo” também arruma talentos, tática e itens. Se algo for cobrado, para na hora."
            : "Pode trocar também talentos e invocação."
        let pergunta = UIAlertController(
            title: "Aplicar no jogo",
            message: resto.isEmpty ? quem : "\(quem)\n\n\(muda)",
            preferredStyle: .alert)
        if !resto.isEmpty {
            let tudo = UIAlertAction(title: patente == nil ? "Tudo" : "Formação, talentos e invocação", style: .default) { [weak self] _ in
                self?.aplicar(time, resto, patente)
            }
            pergunta.addAction(tudo)
            pergunta.preferredAction = tudo
        }
        let nome = resto.isEmpty ? "Aplicar" : "Só a formação"
        pergunta.addAction(UIAlertAction(title: nome, style: .default) { [weak self] _ in self?.aplicar(time, "", patente) })
        pergunta.addAction(UIAlertAction(title: "Cancelar", style: .cancel))
        tela?.present(pergunta, animated: true)
    }

    /// Tudo na formação normal, sem perguntar: quem chama já perguntou.
    func aplicarTudo(_ sugestao: CompViewController.Sugestao) {
        guard espera == nil, let time = sugestao.paraAplicar else { return }
        aplicar(time, sugestao.paraOResto ?? "", nil)
    }

    private func aplicar(_ time: String, _ resto: String, _ patente: Int?) {
        guard let tela else { return }
        en_aplicar(Int32(patente ?? -1), time, resto)
        acompanhar(QuadroDaTroca(em: tela.view))
    }

    private func acompanhar(_ novo: QuadroDaTroca) {
        quadro = novo
        espera = Timer.scheduledTimer(withTimeInterval: 0.3, repeats: true) { [weak self] relogio in
            guard let self, self.tela != nil else { return relogio.invalidate() }
            conferir()
        }
    }

    private func conferir() {
        let lida = texto(en_aplicacao()).flatMap { try? JSONDecoder().decode(QuadroDaTroca.Troca.self, from: Data($0.utf8)) }
        let fechado = QuadroDaTroca.Troca.Parte(nome: "Jogo", como: "falhou", texto: "O jogo não está aberto.")
        let troca = lida ?? QuadroDaTroca.Troca(andamento: nil, feito: nil, erro: fechado.texto, parou: nil, partes: [fechado])
        if troca.andamento == nil { parar() }
        quadro?.mostrar(troca)
    }

    func parar() {
        espera?.invalidate()
        espera = nil
    }
}

/// Um quadro do painel. O toque fora dos botões dele abre o assunto.
private final class Cartao: UIView {
    let pilha = UIStackView()
    private let aoTocar: () -> Void

    init(_ titulo: String, tamanho: CGFloat = 18, destaque: Bool = false, aoTocar: @escaping () -> Void) {
        self.aoTocar = aoTocar
        super.init(frame: .zero)
        backgroundColor = Cor.cartao
        layer.cornerRadius = 18
        layer.borderWidth = 1
        layer.borderColor = (destaque ? Cor.vermelho : Cor.borda).cgColor
        pilha.axis = .vertical
        pilha.spacing = 4
        pilha.translatesAutoresizingMaskIntoConstraints = false
        addSubview(pilha)
        NSLayoutConstraint.activate([
            pilha.topAnchor.constraint(equalTo: topAnchor, constant: 12),
            pilha.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -12),
            pilha.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 14),
            pilha.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -14),
        ])
        let nome = PainelViewController.letra(titulo, tamanho, .bold)
        nome.accessibilityTraits = .button
        pilha.addArrangedSubview(nome)
        addGestureRecognizer(UITapGestureRecognizer(target: self, action: #selector(tocou)))
    }

    required init?(coder: NSCoder) { return nil }

    @objc private func tocou() { aoTocar() }

    /// Troca tudo o que vem depois do título.
    func mostrar(_ partes: [UIView]) {
        pilha.arrangedSubviews.dropFirst().forEach { $0.removeFromSuperview() }
        partes.forEach(pilha.addArrangedSubview)
    }
}

/// O menu do jogo: o time do PvP pronto para aplicar, e o resto a um toque. O jogo continua atrás.
final class PainelViewController: UIViewController {
    private let memoria: Memoria
    /// Fecha o jogo; com `true`, entra de novo na mesma conta.
    private let aoSair: (Bool) -> Void
    private lazy var pvp = Cartao("PvP", tamanho: 24, destaque: true) { [weak self] in self?.abrir(.pvp) }
    private lazy var apice = Cartao("Teste do Ápice") { [weak self] in self?.abrir(.apice) }
    private lazy var agenda = Cartao("Agenda") { [weak self] in self?.abrirAgenda() }
    /// Só os botões dele abrem.
    private let ilusao = Cartao("Ilusão e Kurama") {}
    private let combate = PainelViewController.botaoLeve("Autocombate", "bolt.slash")
    private lazy var evoluir = Cartao("Evoluir") { [weak self] in self?.abrir(.evoluir) }
    private let aplicar = PainelViewController.botaoCheio("Aplicar no jogo")
    private lazy var aplicador = Aplicador(self)
    private var relogio: Timer?

    fileprivate init(memoria: Memoria, aoSair: @escaping (Bool) -> Void) {
        self.memoria = memoria
        self.aoSair = aoSair
        super.init(nibName: nil, bundle: nil)
    }

    required init?(coder: NSCoder) { return nil }

    override var prefersStatusBarHidden: Bool { true }
    override var supportedInterfaceOrientations: UIInterfaceOrientationMask { .landscape }

    override func viewDidLoad() {
        super.viewDidLoad()
        overrideUserInterfaceStyle = .dark
        view.backgroundColor = .black
        Self.porFundo(em: view)

        let conta = Self.botaoLeve("Conta", "person")
        conta.showsMenuAsPrimaryAction = true
        conta.menu = UIMenu(children: [
            UIAction(title: "Relogin", image: UIImage(systemName: "arrow.clockwise")) { [weak self] _ in self?.aoSair(true) },
            UIAction(title: "Logout", image: UIImage(systemName: "rectangle.portrait.and.arrow.right"), attributes: .destructive) { [weak self] _ in
                self?.aoSair(false)
            },
        ])
        let voltar = Self.botaoLeve("Voltar ao jogo", "xmark")
        voltar.addAction(UIAction { [weak self] _ in self?.dismiss(animated: true) }, for: .touchUpInside)
        combate.addAction(UIAction { [weak self] _ in self?.mudarOAutocombate() }, for: .touchUpInside)
        pintarOAutocombate()
        let topo = UIStackView(arrangedSubviews: [Self.letra("Eclipse Ninja", 21, .bold), UIView(), combate, conta, voltar])
        topo.spacing = 10
        topo.alignment = .center
        topo.heightAnchor.constraint(equalToConstant: 36).isActive = true

        aplicar.addAction(UIAction { [weak self] _ in
            guard let self, let pronto = self.time(CompViewController.arquivoDoPvP) else { return }
            aplicador.perguntar(pronto, patente: nil)
        }, for: .touchUpInside)

        let meio = Self.coluna([apice, ilusao])
        let fim = Self.coluna([agenda, evoluir])
        let quadros = UIStackView(arrangedSubviews: [pvp, meio, fim])
        quadros.spacing = 12
        let tudo = UIStackView(arrangedSubviews: [topo, quadros])
        tudo.axis = .vertical
        tudo.spacing = 10
        tudo.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(tudo)
        let area = view.safeAreaLayoutGuide
        NSLayoutConstraint.activate([
            tudo.topAnchor.constraint(equalTo: area.topAnchor, constant: 10),
            tudo.leadingAnchor.constraint(equalTo: area.leadingAnchor, constant: 10),
            tudo.trailingAnchor.constraint(equalTo: area.trailingAnchor, constant: -10),
            tudo.bottomAnchor.constraint(equalTo: view.bottomAnchor, constant: -16),
            meio.widthAnchor.constraint(equalTo: fim.widthAnchor),
            pvp.widthAnchor.constraint(equalTo: meio.widthAnchor, multiplier: 1.55),
        ])

        let botoes = zip(["Perseguição", "Esotérica", "Ataque Básico", "Kurama", "Teste Shinobi"], [CompViewController.Destino.forca, .mente, .vontade, .raposa, .exame]).map { nome, destino -> UIButton in
            let botao = Self.botaoLeve(nome, nil)
            botao.configuration?.attributedTitle = Self.negrito(nome, 11)
            botao.configuration?.contentInsets = .init(top: 6, leading: 4, bottom: 6, trailing: 4)
            botao.addAction(UIAction { [weak self] _ in self?.abrir(destino) }, for: .touchUpInside)
            return botao
        }
        let fileiras = [botoes[..<2], botoes[2..<4], botoes[4...]].map { dois -> UIView in
            let fileira = UIStackView(arrangedSubviews: Array(dois))
            fileira.spacing = 4
            fileira.distribution = .fillProportionally
            return fileira
        }
        ilusao.mostrar([Self.folga()] + fileiras)
        arrumar()
        relogio = Timer.scheduledTimer(withTimeInterval: 20, repeats: true) { [weak self] relogio in
            guard let self else { return relogio.invalidate() }
            arrumarAgenda()
        }
        Agenda.unica.buscar { [weak self] _ in self?.arrumarAgenda() }
    }

    override func viewDidDisappear(_ animated: Bool) {
        super.viewDidDisappear(animated)
        guard isBeingDismissed else { return }
        relogio?.invalidate()
        aplicador.parar()
    }

    private func mudarOAutocombate() {
        let avisado = "avisouDoAutocombate"
        guard !memoria.autocombate, !UserDefaults.standard.bool(forKey: avisado) else {
            memoria.autocombate.toggle()
            return pintarOAutocombate()
        }
        let pergunta = UIAlertController(
            title: "Ligar o autocombate?",
            message: "Dentro das suas lutas ele usa as esotéricas por você. Fora delas não faz nada.\n\nÉ automação: se o servidor proibir, pode punir a conta.",
            preferredStyle: .alert)
        pergunta.addAction(UIAlertAction(title: "Cancelar", style: .cancel))
        pergunta.addAction(UIAlertAction(title: "Ligar", style: .default) { [weak self] _ in
            UserDefaults.standard.set(true, forKey: avisado)
            self?.memoria.autocombate = true
            self?.pintarOAutocombate()
        })
        present(pergunta, animated: true)
    }

    private func pintarOAutocombate() {
        let ligado = memoria.autocombate
        combate.configuration?.attributedTitle = Self.negrito(ligado ? "Autocombate ligado" : "Autocombate", 13)
        combate.configuration?.image = UIImage(systemName: ligado ? "bolt.fill" : "bolt.slash", withConfiguration: UIImage.SymbolConfiguration(pointSize: 12, weight: .semibold))
        combate.configuration?.baseForegroundColor = ligado ? .systemGreen : .white
        combate.accessibilityValue = ligado ? "Ligado" : "Desligado"
    }

    private func time(_ arquivo: String) -> CompViewController.Sugestao? { memoria.ultima(arquivo)?.montagem?.sugestoes.first }

    private static func retrato(_ dados: [UInt8]?) -> UIImageView {
        let retrato = UIImageView(image: dados.flatMap { UIImage(data: Data($0)) } ?? UIImage(systemName: "person.fill"))
        retrato.contentMode = .scaleAspectFit
        retrato.tintColor = Cor.apagada
        return retrato
    }

    private func retratos(_ arquivo: String) -> [UIImageView] {
        let imagens = memoria.ultima(arquivo)?.imagens ?? [:]
        return (time(arquivo)?.ninjas ?? []).map { ninja in
            let retrato = Self.retrato(imagens[ninja.retrato])
            retrato.setContentHuggingPriority(.defaultLow, for: .vertical)
            retrato.setContentCompressionResistancePriority(.init(1), for: .vertical)
            retrato.setContentCompressionResistancePriority(.init(1), for: .horizontal)
            return retrato
        }
    }

    private func arrumar() {
        arrumarPvP()
        arrumarAgenda()
        let patente = CompViewController.patente
        let doApice = patente.map(CompViewController.arquivo) ?? ""
        if let patente, let pronto = time(doApice) {
            let lutas = pronto.lutas.map { "\(patente): venceu \($0.0) de \($0.1)" } ?? "\(patente): ainda sem lutas"
            let fileira = UIStackView(arrangedSubviews: retratos(doApice))
            fileira.distribution = .fillEqually
            apice.mostrar([Self.apagada(lutas), fileira])
        } else {
            apice.mostrar([
                Self.apagada("Um time por patente, que aprende com as suas lutas"), Self.folga(),
                Self.letra(patente.map { "Montar o de \($0) ›" } ?? "Escolher a patente ›", 14, .bold, Cor.viva),
            ])
        }
        let link = Self.letra("Ver o que falta ›", 14, .bold, Cor.viva)
        let guardada = memoria.ultima("evoluir")
        guard let alvo = guardada?.montagem?.evolucao?.listas.first?.alvos.first else {
            return evoluir.mostrar([Self.apagada("Quem buscar para PvP, Ilusão e PvE"), Self.folga(), link])
        }
        let retrato = Self.retrato(guardada?.imagens?[alvo.retrato])
        retrato.widthAnchor.constraint(equalToConstant: 38).isActive = true
        retrato.heightAnchor.constraint(equalToConstant: 38).isActive = true
        let quem = UIStackView(arrangedSubviews: [retrato, Self.letra(separar(alvo.nome).0, 14, .semibold)])
        quem.spacing = 8
        quem.alignment = .center
        evoluir.mostrar([Self.apagada("Próximo ninja a buscar para o PvP"), quem, Self.folga(), link])
    }

    private func arrumarPvP() {
        // As vitórias vezes 100 mais as lutas.
        let placar = Int(en_placar())
        let recente = placar == 0 ? "Ainda sem lutas anotadas" : "Venceu \(placar / 100) das últimas \(placar % 100)"
        guard let sugestao = time(CompViewController.arquivoDoPvP) else {
            let montar = Self.botaoCheio("Montar meu time")
            montar.addAction(UIAction { [weak self] _ in self?.abrir(.pvp) }, for: .touchUpInside)
            pvp.mostrar([Self.apagada("A comp do melhor do ranking com o seu personagem, se você tem os ninjas. Troca se perder demais."), Self.apagada(recente), Self.folga(), montar])
            return
        }
        var frase = "Com os seus ninjas"
        if let (vitorias, lutas) = sugestao.lutas {
            frase = "Você venceu \(vitorias) de \(lutas) com este time"
        } else if let placar = sugestao.placar {
            frase = "Vence \(placar.vitorias) dos \(placar.times.count) times do ranking na simulação"
        }
        let caixas = zip(retratos(CompViewController.arquivoDoPvP), sugestao.ninjas).map { retrato, ninja -> UIView in
            let nome = Self.letra(separar(ninja.nome).0, 13, .semibold)
            nome.setContentHuggingPriority(.init(1), for: .vertical)
            let caixa = UIStackView(arrangedSubviews: [retrato, nome])
            caixa.spacing = 8
            caixa.isLayoutMarginsRelativeArrangement = true
            caixa.directionalLayoutMargins = .init(top: 4, leading: 8, bottom: 4, trailing: 8)
            caixa.backgroundColor = Cor.campo
            caixa.layer.cornerRadius = 12
            retrato.widthAnchor.constraint(equalToConstant: 46).isActive = true
            return caixa
        }
        let fileiras = stride(from: 0, to: caixas.count, by: 2).map { i -> UIStackView in
            let fileira = UIStackView(arrangedSubviews: Array(caixas[i..<min(i + 2, caixas.count)]))
            fileira.distribution = .fillEqually
            fileira.spacing = 8
            return fileira
        }
        let grade = UIStackView(arrangedSubviews: fileiras)
        grade.axis = .vertical
        grade.distribution = .fillEqually
        grade.spacing = 8
        aplicar.isHidden = sugestao.paraAplicar == nil
        pvp.mostrar([Self.apagada("\(recente)\n\(frase)"), grade, aplicar])
        pvp.pilha.setCustomSpacing(10, after: grade)
    }

    private func arrumarAgenda() {
        let agora = Date().timeIntervalSince1970
        let proximos = Agenda.unica.eventos().filter { $0.abre > agora && !$0.porDias }.sorted { $0.abre < $1.abre }.prefix(3)
        guard !proximos.isEmpty else {
            agenda.mostrar([Self.apagada("Sem agenda disponível agora."), Self.folga(), Self.letra("Ver tudo ›", 14, .bold, Cor.viva)])
            return
        }
        let linhas = proximos.enumerated().map { i, evento -> UIView in
            let tamanho: CGFloat = i == 0 ? 15 : 12.5
            let falta = Self.letra(Agenda.falta(evento.abre - agora), tamanho, .bold, Cor.viva)
            falta.setContentHuggingPriority(.required, for: .horizontal)
            falta.setContentCompressionResistancePriority(.required, for: .horizontal)
            let linha = UIStackView(arrangedSubviews: [Self.letra(evento.nome, tamanho, i == 0 ? .semibold : .regular), falta])
            linha.spacing = 8
            return linha
        }
        agenda.mostrar([Self.apagada("Vem aí")] + linhas + [Self.folga()])
    }

    private func abrir(_ destino: CompViewController.Destino) {
        guard presentedViewController == nil else { return }
        let comp = CompViewController(destino, memoria: memoria) { [weak self] in self?.arrumar() }
        comp.modalPresentationStyle = .overFullScreen
        present(comp, animated: true)
    }

    private func abrirAgenda() {
        guard presentedViewController == nil else { return }
        let tela = AgendaViewController()
        tela.modalPresentationStyle = .overFullScreen
        present(tela, animated: true)
    }

    // MARK: Peças

    /// O desenho da tela de login, mais escuro, atrás de tudo o que já está em `tela`.
    @discardableResult
    fileprivate static func porFundo(em tela: UIView) -> UIView {
        let fundo = UIImageView(image: Bundle.main.path(forResource: "fundo", ofType: "jpg").flatMap(UIImage.init(contentsOfFile:)))
        fundo.contentMode = .scaleAspectFill
        fundo.clipsToBounds = true
        fundo.alpha = 0.55
        fundo.frame = tela.bounds
        fundo.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        tela.insertSubview(fundo, at: 0)
        return fundo
    }

    fileprivate static func letra(_ texto: String, _ tamanho: CGFloat, _ peso: UIFont.Weight = .regular, _ cor: UIColor = .white) -> UILabel {
        let rotulo = UILabel()
        rotulo.text = texto
        rotulo.font = .systemFont(ofSize: tamanho, weight: peso)
        rotulo.textColor = cor
        rotulo.adjustsFontSizeToFitWidth = true
        rotulo.minimumScaleFactor = 0.7
        rotulo.setContentHuggingPriority(.required, for: .vertical)
        return rotulo
    }

    fileprivate static func apagada(_ texto: String) -> UILabel {
        let rotulo = letra(texto, 12.5, .regular, Cor.apagada)
        rotulo.numberOfLines = 3
        return rotulo
    }

    /// Empurra o que vem depois para o fundo.
    fileprivate static func folga() -> UIView {
        let vazio = UIView()
        vazio.setContentHuggingPriority(.init(1), for: .vertical)
        return vazio
    }

    private static func coluna(_ partes: [UIView]) -> UIStackView {
        let coluna = UIStackView(arrangedSubviews: partes)
        coluna.axis = .vertical
        coluna.distribution = .fillEqually
        coluna.spacing = 12
        return coluna
    }

    fileprivate static func negrito(_ texto: String, _ tamanho: CGFloat) -> AttributedString {
        AttributedString(texto, attributes: AttributeContainer([.font: UIFont.systemFont(ofSize: tamanho, weight: .semibold)]))
    }

    fileprivate static func botaoCheio(_ nome: String) -> UIButton {
        var forma = UIButton.Configuration.filled()
        forma.attributedTitle = negrito(nome, 15)
        forma.titleLineBreakMode = .byTruncatingTail
        forma.baseBackgroundColor = Cor.vinho
        forma.baseForegroundColor = .white
        forma.background.cornerRadius = 12
        let botao = UIButton(configuration: forma)
        botao.heightAnchor.constraint(equalToConstant: 42).isActive = true
        return botao
    }

    fileprivate static func botaoLeve(_ nome: String, _ simbolo: String?) -> UIButton {
        var forma = UIButton.Configuration.filled()
        forma.attributedTitle = negrito(nome, 13)
        forma.image = simbolo.flatMap { UIImage(systemName: $0, withConfiguration: UIImage.SymbolConfiguration(pointSize: 12, weight: .semibold)) }
        forma.imagePadding = 6
        forma.titleLineBreakMode = .byTruncatingTail
        forma.contentInsets = .init(top: 8, leading: 10, bottom: 8, trailing: 10)
        forma.baseBackgroundColor = Cor.campo
        forma.baseForegroundColor = .white
        forma.background.cornerRadius = 12
        forma.background.strokeColor = Cor.borda
        forma.background.strokeWidth = 1
        return UIButton(configuration: forma)
    }
}

// MARK: - Agenda

/// Um evento do jogo, em segundos desde 1970.
private struct Evento: Codable {
    let nome: String
    let abre, fecha: Double

    /// Os de horário fixo duram horas; os que ficam dias no ar são campanhas, com prazo para acabar.
    var porDias: Bool { fecha - abre > 24 * 3600 }
}

/// A agenda que o servidor publica para o launcher. É uma leitura sem login: não passa pela conta nem pelo jogo.
private final class Agenda {
    static let unica = Agenda()
    static let validade: TimeInterval = 5 * 60
    /// Quanto antes de abrir o aviso toca.
    private static let antes: Double = 5 * 60
    /// O iOS guarda 64 avisos por app.
    private static let maximo = 60
    private static let categoria = "evento"
    /// Fora da `Rede.unica`, que entrega ao motor tudo o que recebe.
    private let rede: URLSession = {
        let modo = URLSessionConfiguration.ephemeral
        modo.timeoutIntervalForRequest = 10
        return URLSession(configuration: modo)
    }()
    private let central = UNUserNotificationCenter.current()

    /// O da última entrada: 0 é o S1 e 1 o S2.
    var servidor: Int { UserDefaults.standard.integer(forKey: "servidor") }

    /// Os últimos que o site mandou e que ainda não acabaram.
    func eventos(_ onde: Int? = nil) -> [Evento] {
        let dados = UserDefaults.standard.data(forKey: "agenda-\(onde ?? servidor)")
        let todos = dados.flatMap { try? JSONDecoder().decode([Evento].self, from: $0) } ?? []
        let agora = Date().timeIntervalSince1970
        return todos.filter { $0.fecha > agora }
    }

    /// Diz se deu certo. Se não deu, os eventos e os avisos de antes continuam valendo.
    func buscar(_ qual: Int? = nil, _ depois: @escaping (Bool) -> Void) {
        let onde = qual ?? servidor
        guard let endereco = URL(string: "https://eclipseninja-teste.duckdns.org\(onde == 1 ? "/s2" : "")/novidades") else { return }
        rede.dataTask(with: endereco) { [weak self] dados, resposta, _ in
            let lidos = (resposta as? HTTPURLResponse)?.statusCode == 200 ? dados.flatMap(Self.ler) : nil
            DispatchQueue.main.async {
                if let lidos {
                    UserDefaults.standard.set(try? JSONEncoder().encode(lidos), forKey: "agenda-\(onde)")
                    self?.marcarAvisos()
                }
                depois(lidos != nil)
            }
        }.resume()
    }

    /// Um item estragado não derruba os outros.
    private static func ler(_ dados: Data) -> [Evento]? {
        guard let tudo = try? JSONSerialization.jsonObject(with: dados) as? [String: Any],
              let lista = tudo["agenda"] as? [Any] else { return nil }
        let lidos = lista.prefix(100).compactMap { item -> Evento? in
            guard let item = item as? [String: Any], let nome = item["nome"] as? String, !nome.isEmpty,
                  let abre = item["abre"] as? Double, let fecha = item["fecha"] as? Double, fecha > abre else { return nil }
            return Evento(nome: nome, abre: abre, fecha: fecha)
        }
        // Se nenhum serve, o site mudou de formato: valem os de antes.
        return lidos.isEmpty && !lista.isEmpty ? nil : lidos
    }

    // MARK: Avisos

    /// Com a pré-visualização oculta, o iOS trocaria o nome do evento por "Notificação".
    func mostrarNomes() {
        central.setNotificationCategories([UNNotificationCategory(
            identifier: Self.categoria, actions: [], intentIdentifiers: [],
            hiddenPreviewsBodyPlaceholder: "O evento está para abrir.", options: .hiddenPreviewsShowTitle)])
    }

    /// Ao abrir o app: marca os avisos dos próximos dias, nos servidores em que ele escolheu algum.
    func renovarAvisos() {
        for onde in 0...1 where escolhidos.contains(where: { $0.hasPrefix("\(onde)|") }) { buscar(onde) { _ in } }
    }

    private var escolhidos: Set<String> {
        get { Set(UserDefaults.standard.stringArray(forKey: "avisosDaAgenda") ?? []) }
        set { UserDefaults.standard.set(Array(newValue), forKey: "avisosDaAgenda") }
    }

    func avisa(_ nome: String) -> Bool { escolhidos.contains("\(servidor)|\(nome)") }

    /// Liga ou desliga o aviso; devolve em `depois` o que não deu certo.
    func mudar(_ evento: Evento, _ depois: @escaping (String?) -> Void) {
        let chave = "\(servidor)|\(evento.nome)"
        if escolhidos.contains(chave) {
            escolhidos.remove(chave)
            marcarAvisos()
            return depois(nil)
        }
        central.requestAuthorization(options: [.alert, .sound]) { [weak self] deixou, _ in
            DispatchQueue.main.async {
                guard deixou else { return depois("O iPhone está bloqueando os avisos. Libere em Ajustes › Notificações › Eclipse 2.0.") }
                self?.escolhidos.insert(chave)
                self?.marcarAvisos(recem: chave)
                depois(nil)
            }
        }
    }

    /// Deixa marcados no iOS só os avisos escolhidos dos eventos que o site mandou. Perto da hora só o que acabou de
    /// ser escolhido ganha aviso: os outros já tocaram.
    private func marcarAvisos(recem: String? = nil) {
        let agora = Date().timeIntervalSince1970
        var pedidos: [(quando: Double, pedido: UNNotificationRequest)] = []
        var ficam: Set<String> = []
        for onde in 0...1 {
            for evento in eventos(onde) where escolhidos.contains("\(onde)|\(evento.nome)") {
                let chave = "\(onde)|\(evento.nome)"
                let identidade = "agenda|\(chave)|\(Int(evento.abre))"
                ficam.insert(identidade)
                let quando = evento.abre - Self.antes > agora + 1 ? evento.abre - Self.antes : evento.abre
                guard quando > agora + 1, quando < evento.abre || chave == recem else { continue }
                let aviso = UNMutableNotificationContent()
                aviso.title = evento.nome
                aviso.body = "\(evento.nome) abre às \(Self.relogio(evento.abre)) no \(onde == 0 ? "S1 — Origem" : "S2 — Penumbra")."
                aviso.categoryIdentifier = Self.categoria
                aviso.sound = UNNotificationSound(named: UNNotificationSoundName("aviso-alto.wav"))
                let gatilho = UNTimeIntervalNotificationTrigger(timeInterval: quando - agora, repeats: false)
                pedidos.append((quando, UNNotificationRequest(identifier: identidade, content: aviso, trigger: gatilho)))
            }
        }
        let querem = pedidos.sorted { $0.quando < $1.quando }.prefix(Self.maximo).map(\.pedido)
        // O aviso marcado para a hora exata só entra em `querem` no toque, e não pode sair depois.
        let central = central
        central.getPendingNotificationRequests { [ficam] marcados in
            let sobram = marcados.map(\.identifier).filter { $0.hasPrefix("agenda|") && !ficam.contains($0) }
            central.removePendingNotificationRequests(withIdentifiers: sobram)
            querem.forEach { central.add($0) }
        }
    }

    // MARK: Textos

    private static let formato: DateFormatter = {
        let formato = DateFormatter()
        formato.locale = Locale(identifier: "pt_BR")
        return formato
    }()

    /// Sem o dia: o aviso é escrito dias antes de tocar.
    private static func relogio(_ quando: Double) -> String {
        formato.dateFormat = "HH:mm"
        return formato.string(from: Date(timeIntervalSince1970: quando))
    }

    static func hora(_ quando: Double) -> String {
        let data = Date(timeIntervalSince1970: quando)
        let calendario = Calendar.current
        formato.dateFormat = "HH:mm"
        let hora = formato.string(from: data)
        if calendario.isDateInToday(data) { return "hoje às \(hora)" }
        if calendario.isDateInTomorrow(data) { return "amanhã às \(hora)" }
        formato.dateFormat = "EEE dd/MM"
        return "\(formato.string(from: data)) às \(hora)"
    }

    static func falta(_ segundos: Double) -> String {
        let minutos = max(1, Int((segundos / 60).rounded(.up)))
        if minutos < 60 { return "\(minutos) min" }
        if minutos < 24 * 60 { return "\(minutos / 60) h \(String(format: "%02d", minutos % 60))" }
        return "\(minutos / 1440) d \(minutos % 1440 / 60) h"
    }
}

/// Tudo o que está aberto e o que vem, com o aviso de cada um. As horas são as do iPhone.
private final class AgendaViewController: UIViewController {
    private let recado = PainelViewController.apagada("")
    private let lista = UIStackView()
    private var relogio: Timer?
    private var ultimaBusca = Date.distantPast

    override var prefersStatusBarHidden: Bool { true }
    override var supportedInterfaceOrientations: UIInterfaceOrientationMask { .landscape }

    override func viewDidLoad() {
        super.viewDidLoad()
        overrideUserInterfaceStyle = .dark
        view.backgroundColor = .black
        PainelViewController.porFundo(em: view)
        let voltar = PainelViewController.botaoLeve("Voltar", "chevron.left")
        voltar.addAction(UIAction { [weak self] _ in self?.dismiss(animated: true) }, for: .touchUpInside)
        let nome = "Agenda do \(Agenda.unica.servidor == 0 ? "S1 — Origem" : "S2 — Penumbra")"
        let topo = UIStackView(arrangedSubviews: [voltar, PainelViewController.letra(nome, 18, .bold), UIView()])
        topo.spacing = 12
        topo.alignment = .center
        topo.heightAnchor.constraint(equalToConstant: 36).isActive = true
        lista.axis = .vertical
        lista.spacing = 6
        lista.translatesAutoresizingMaskIntoConstraints = false
        let rolagem = UIScrollView()
        rolagem.addSubview(lista)
        let tudo = UIStackView(arrangedSubviews: [topo, recado, rolagem])
        tudo.axis = .vertical
        tudo.spacing = 6
        tudo.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(tudo)
        let area = view.safeAreaLayoutGuide
        let conteudo = rolagem.contentLayoutGuide
        NSLayoutConstraint.activate([
            tudo.topAnchor.constraint(equalTo: area.topAnchor, constant: 10),
            tudo.leadingAnchor.constraint(equalTo: area.leadingAnchor, constant: 10),
            tudo.trailingAnchor.constraint(equalTo: area.trailingAnchor, constant: -10),
            tudo.bottomAnchor.constraint(equalTo: view.bottomAnchor),
            lista.topAnchor.constraint(equalTo: conteudo.topAnchor),
            lista.bottomAnchor.constraint(equalTo: conteudo.bottomAnchor, constant: -20),
            lista.leadingAnchor.constraint(equalTo: conteudo.leadingAnchor),
            lista.trailingAnchor.constraint(equalTo: conteudo.trailingAnchor),
            lista.widthAnchor.constraint(equalTo: rolagem.frameLayoutGuide.widthAnchor),
        ])
        dizer(nil)
        atualizar()
        relogio = Timer.scheduledTimer(withTimeInterval: 30, repeats: true) { [weak self] relogio in
            guard let self else { return relogio.invalidate() }
            atualizar()
        }
        NotificationCenter.default.addObserver(self, selector: #selector(atualizar), name: UIApplication.didBecomeActiveNotification, object: nil)
    }

    override func viewDidDisappear(_ animated: Bool) {
        super.viewDidDisappear(animated)
        if isBeingDismissed { relogio?.invalidate() }
    }

    private func dizer(_ problema: String?) {
        recado.text = problema ?? "No horário do seu iPhone. O sino avisa 5 minutos antes; abra o app para renovar os avisos dos próximos dias."
        recado.textColor = problema == nil ? Cor.apagada : .systemOrange
    }

    @objc private func atualizar() {
        mostrar()
        guard Date().timeIntervalSince(ultimaBusca) >= Agenda.validade else { return }
        ultimaBusca = Date()
        Agenda.unica.buscar { [weak self] certo in
            self?.dizer(certo ? nil : "O site do jogo não respondeu. Mostrando a última agenda que ele mandou.")
            self?.mostrar()
        }
    }

    private func mostrar() {
        lista.arrangedSubviews.forEach { $0.removeFromSuperview() }
        let agora = Date().timeIntervalSince1970
        let eventos = Agenda.unica.eventos()
        let abertos = eventos.filter { $0.abre <= agora }.sorted { $0.fecha < $1.fecha }
        let proximos = eventos.filter { $0.abre > agora }.sorted { $0.abre < $1.abre }
        let partes = [
            ("Horário fixo · vem aí", proximos.filter { !$0.porDias }), ("Horário fixo · aberto agora", abertos.filter { !$0.porDias }),
            ("Por tempo limitado · vem aí", proximos.filter { $0.porDias }), ("Por tempo limitado · aberto agora", abertos.filter { $0.porDias }),
        ]
        for (titulo, parte) in partes where !parte.isEmpty {
            lista.addArrangedSubview(PainelViewController.letra(titulo, 14, .bold, Cor.viva))
            parte.forEach { lista.addArrangedSubview(linha($0, agora)) }
        }
        if eventos.isEmpty { lista.addArrangedSubview(PainelViewController.apagada("Sem agenda disponível agora.")) }
    }

    private func linha(_ evento: Evento, _ agora: Double) -> UIView {
        let aberto = evento.abre <= agora
        let quando = aberto
            ? "até \(Agenda.hora(evento.fecha)) · faltam \(Agenda.falta(evento.fecha - agora))"
            : "\(Agenda.hora(evento.abre)) · em \(Agenda.falta(evento.abre - agora))"
        let nome = PainelViewController.letra(evento.nome, 15, .semibold)
        nome.setContentHuggingPriority(.init(1), for: .horizontal)
        let tudo = UIStackView(arrangedSubviews: [nome, PainelViewController.letra(quando, 13, .regular, Cor.apagada)])
        let liga = Agenda.unica.avisa(evento.nome)
        // O sino de um evento aberto só serve para desligar.
        if !aberto || liga {
            var forma = UIButton.Configuration.plain()
            forma.image = UIImage(systemName: liga ? "bell.fill" : "bell")
            forma.baseForegroundColor = liga ? Cor.viva : Cor.apagada
            let sino = UIButton(configuration: forma, primaryAction: UIAction { [weak self] _ in
                Agenda.unica.mudar(evento) { problema in
                    self?.dizer(problema)
                    self?.mostrar()
                }
            })
            sino.accessibilityLabel = liga ? "Não avisar de \(evento.nome)" : "Avisar de \(evento.nome)"
            tudo.addArrangedSubview(sino)
        }
        tudo.spacing = 10
        tudo.alignment = .center
        tudo.isLayoutMarginsRelativeArrangement = true
        tudo.directionalLayoutMargins = .init(top: 0, leading: 14, bottom: 0, trailing: 8)
        tudo.backgroundColor = Cor.campo
        tudo.layer.cornerRadius = 12
        tudo.heightAnchor.constraint(equalToConstant: 44).isActive = true
        return tudo
    }
}

// MARK: - Melhor comp

/// Os times que o motor sugere com os ninjas do jogador (nativo/src/comp.rs). O jogo continua atrás.
final class CompViewController: UIViewController {
    fileprivate struct Item: Decodable { let nome, icone: String }
    fileprivate struct Sugestao: Decodable {
        struct Membro: Decodable {
            let id: Int?
            let nome: String
            let casa: Int
            let retrato: String
        }
        /// Uma esotérica e as rodadas em que ela deve sair.
        struct Vez: Decodable {
            let nome, retrato, esoterica: String
            let rodadas: [Int]
        }
        struct Elo: Decodable {
            let quem: String
            let habilidade: Item
            let depois: String
        }
        struct Usado: Decodable {
            let nome: String
            let times: Int
        }
        /// Contra quais times do ranking a comp ganha; só no PvP.
        struct Placar: Decodable {
            struct Confronto: Decodable {
                let ninjas: [String]
                let venceu: Bool
            }
            let vitorias: Int
            /// O mesmo com os atributos de verdade, se o servidor mandou.
            let comOsAtributos: Int?
            let times: [Confronto]

            enum CodingKeys: String, CodingKey {
                case vitorias, times
                case comOsAtributos = "com_os_atributos"
            }
        }
        /// As lutas de verdade do jogador no PvP ou nesta patente. Cada par é quantas venceu e quantas lutou.
        struct Historico: Decodable {
            struct Time: Decodable {
                let ninjas: [String]
                let lutas: [Int]
            }
            let recentes: [Int]
            let times: [Time]
        }
        let nota: Int
        let perseguicoesPorRodada: Double
        /// Em %: esotérica, perseguição e ataque padrão.
        let dano: [Int]
        /// Os do time que o ranking do PvP usa.
        let usados: [Usado]
        let timesDoRanking: Int
        let observacao: String
        /// Quantas o jogador venceu e quantas lutou com este time.
        let minhasLutas: [Int]?
        let placar: Placar?
        let historico: Historico?
        let ninjas: [Membro]
        /// Na ordem de soltar.
        let esotericas: [Vez]
        let sobreAsEsotericas: String
        let talentos: [Item]
        /// A que persegue com o principal, e de onde ela veio.
        let invocacao: Item?
        let sobreAInvocacao: String
        /// O que `en_aplicar` espera para deixar tudo pronto, e não só a formação.
        let paraOResto: String?
        let tatica: String?
        /// O bônus da tática em cada casa; vazio sem tática.
        let casas: [String]
        let sobreATatica: String
        let ajuda: Item?
        let sobreAAjuda: String
        /// A que vale evoluir; pode ser a mesma.
        let ajudaEvoluir: Item?
        let sobreEvoluir: String
        let corrente: [Elo]

        enum CodingKeys: String, CodingKey {
            case nota, dano, usados, observacao, placar, historico, ninjas, esotericas, talentos, invocacao, tatica, casas, ajuda, corrente
            case perseguicoesPorRodada = "perseguicoes_por_rodada"
            case timesDoRanking = "times_do_ranking"
            case minhasLutas = "minhas_lutas"
            case sobreATatica = "sobre_a_tatica"
            case sobreAsEsotericas = "sobre_as_esotericas"
            case sobreAInvocacao = "sobre_a_invocacao"
            case paraOResto = "para_o_resto"
            case sobreAAjuda = "sobre_a_ajuda"
            case ajudaEvoluir = "ajuda_evoluir"
            case sobreEvoluir = "sobre_evoluir"
        }

        var lutas: (Int, Int)? { minhasLutas.flatMap { $0.count == 2 ? ($0[0], $0[1]) : nil } }
        /// O que `en_aplicar` espera; nada se falta o número de algum.
        var paraAplicar: String? {
            let postos = ninjas.compactMap { ninja in ninja.id.map { "\($0):\(ninja.casa)" } }
            return postos.count == 4 ? postos.joined(separator: ",") : nil
        }
    }
    /// O que buscar e que personagem usar, na aba Evoluir.
    fileprivate struct Evolucao: Decodable {
        struct Alvo: Decodable {
            let nome, retrato, ganho, motivo, origem: String
            let time: [String]
        }
        struct Lista: Decodable {
            let titulo, sobre: String
            let alvos: [Alvo]
        }
        struct Principal: Decodable {
            let nome, retrato: String
            let atual: Bool
            let usam: Int
            /// De cada 100 lutas, com os mesmos ninjas da comp do PvP.
            let vence: Double
        }
        struct Formacao: Decodable {
            let time: [String]
            let vence: Double
        }
        /// A comp da aba PvP.
        let timeDeHoje: [String]
        let times: Int
        /// A que está no jogo, se é outra.
        let formacao: Formacao?
        let listas: [Lista]
        /// O que pegar com o que está na bolsa.
        struct Resgate: Decodable {
            let nome, retrato, como: String
            let recruta: Bool
            let ganho: Double
        }
        let resgates: [Resgate]
        let sobreOsResgates: String
        /// O que pegar nos baús de invocação.
        let invocacoes: [Resgate]
        let sobreAsInvocacoes: String
        let principais: [Principal]
        let sobreOPrincipal: String

        enum CodingKeys: String, CodingKey {
            case times, formacao, listas, resgates, invocacoes, principais
            case timeDeHoje = "time_de_hoje"
            case sobreOsResgates = "sobre_os_resgates"
            case sobreAsInvocacoes = "sobre_as_invocacoes"
            case sobreOPrincipal = "sobre_o_principal"
        }
    }
    /// Os ninjas mais usados no ranking, para o PvP, e o que focar, para a Stack.
    fileprivate struct Padrao: Decodable {
        struct Usado: Decodable {
            let nome, retrato, onde: String
            let tem: Bool
            let times, noTopo: Int

            enum CodingKeys: String, CodingKey {
                case nome, retrato, onde, tem, times
                case noTopo = "no_topo"
            }
        }
        struct Vez: Decodable { let quem, onde: String }
        struct Plano: Decodable {
            struct Objetivo: Decodable {
                struct Alvo: Decodable {
                    struct Nivel: Decodable {
                        let nome, imagem: String
                        let hoje, meta: Int
                        /// As peças abaixo da meta, com o nível de cada uma.
                        let faltam: String
                    }
                    let nome, imagem, texto: String
                    /// Onde começar; só um.
                    let foco: Bool
                    let metas: [Nivel]
                }
                let resumo, sobre: String
                let alvos: [Alvo]
            }
            struct Foco: Decodable {
                struct Etapa: Decodable { let imagem, nome, texto, ganho: String }
                enum Quando: String, Decodable { case agora, juntar, outros }
                let quando: Quando
                let titulo, imagem, ganho, sobre: String
                let passos: [Etapa]
            }
            let resumo: String
            let objetivo: Objetivo?
            let focos: [Foco]
            let avisos: [String]
        }
        let times: Int
        let ninjas: [Usado]
        /// As metas de atributos do ranking; vazio com poucos times.
        let stack: [Vez]
        /// O objetivo e onde gastar os materiais; só vem na aba Stack.
        let alocar: Plano?
    }
    fileprivate struct Resposta: Decodable {
        struct Montagem: Decodable {
            let titulo: String
            let aviso: String?
            let sugestoes: [Sugestao]
            let evolucao: Evolucao?
            let padrao: Padrao?
        }
        let andamento: String?
        let erro: String?
        let montagem: Montagem?
        let imagens: [String: [UInt8]]?
    }

    private struct Opcao {
        let nome: String
        var arquivo: String
        let simbolo, sobre: String
        /// O número que `en_montar_comp` espera.
        var aba = 0
    }

    /// O que a tela monta, na ordem de `opcoes`.
    fileprivate enum Destino: Int { case forca, mente, vontade, pvp, evoluir, apice, raposa, stack, exame }

    private static let opcoes = [
        Opcao(nome: "Ilusão de Perseguição", arquivo: "forca", simbolo: "link", sobre: "Ilusão Infinita"),
        Opcao(nome: "Ilusão de Esotérica", arquivo: "mente", simbolo: "sparkles", sobre: "Ilusão Infinita", aba: 1),
        Opcao(nome: "Ilusão de Ataque Básico", arquivo: "vontade", simbolo: "flame.fill", sobre: "Ilusão Infinita", aba: 2),
        Opcao(nome: "PvP", arquivo: "pvp", simbolo: "person.2.fill", sobre: "Contra jogadores", aba: 3),
        Opcao(nome: "Evoluir", arquivo: "evoluir", simbolo: "arrow.up.circle.fill", sobre: "O que buscar", aba: 4),
        Opcao(nome: "Teste do Ápice", arquivo: "apice", simbolo: "crown.fill", sobre: "Um time por patente", aba: 5),
        Opcao(nome: "Evento Kurama", arquivo: "raposa", simbolo: "pawprint.fill", sobre: "Raposa de Nove Caudas", aba: 7),
        Opcao(nome: "Stack", arquivo: "stack", simbolo: "square.stack.3d.up.fill", sobre: "O que focar primeiro", aba: 8),
        Opcao(nome: "Teste Shinobi", arquivo: "exame", simbolo: "building.columns.fill", sobre: "Para o seu andar", aba: 9),
    ]
    /// As patentes do Teste do Ápice, na ordem que `en_montar_comp` espera. Só a tocada é montada.
    private static let patentes = [("Genin", 14), ("Chunin", 17), ("Jonin", 20), ("Kage", 23), ("Super Kage", 26), ("Sábio", 30)].map {
        Opcao(nome: $0.0, arquivo: arquivo($0.0), simbolo: "crown.fill", sobre: "Até \($0.1) fichas")
    }
    fileprivate static func arquivo(_ patente: String) -> String {
        "apice-" + patente.lowercased().replacingOccurrences(of: " ", with: "-")
    }
    /// A última patente escolhida; nada antes da primeira vez.
    fileprivate static var patente: String? { UserDefaults.standard.string(forKey: "patente") }
    fileprivate static let arquivoDoPvP = "pvp"
    private let recado = UILabel()
    /// Na folha o título não aparece; aqui diz o que está aberto.
    private let nome = PainelViewController.letra("", 15, .bold)
    private lazy var patentes = montarBotoes(CompViewController.patentes) { [weak self] qual in
        self?.montar(.apice, patente: qual)
    }
    /// No Teste Shinobi, o andar.
    private lazy var outraPatente = botao("Outra patente", nil) { $0.destino == .exame ? $0.perguntarOAndar() : $0.perguntarAPatente() }
    /// O jogador já mandou aplicar assim que o time ficar pronto.
    private var aplicarAoMontar = false
    private var perguntou = false
    /// Vai e volta entre a comp do PvP e o que focar.
    private lazy var stack = botao("Stack", nil) { $0.montar($0.destino == .pvp ? .stack : .pvp) }
    private lazy var refazer = icone("Montar de novo", "arrow.clockwise") {
        $0.montar($0.destino, patente: $0.qualPatente, deNovo: true)
    }
    private let aplicar = PainelViewController.botaoCheio("Aplicar no jogo")
    private lazy var aplicador = Aplicador(self)
    private var destino: Destino
    private var qualPatente = 0
    private let memoria: Memoria
    private let aoFechar: () -> Void
    private var escolhida = CompViewController.opcoes[0]
    private let escolha = UISegmentedControl()
    private let rolagem = UIScrollView()
    private lazy var salvar = icone("Salvar PNG", "square.and.arrow.up") { $0.compartilhar() }
    private var titulo = ""
    private var sugestoes: [Sugestao] = []
    private var evolucao: Evolucao?
    private var padrao: Padrao?
    private var imagens: [String: UIImage] = [:]
    private var folha: UIView?
    private var espera: Timer?

    private var demora: String {
        escolhida.arquivo.hasPrefix("apice")
            ? "Testando times de \(escolhida.nome), \(escolhida.sobre.lowercased())…"
            : escolhida.arquivo == "stack" ? "Contando os times do ranking…" : "Montando os times com seus ninjas…"
    }

    override var supportedInterfaceOrientations: UIInterfaceOrientationMask { .landscape }

    fileprivate init(_ destino: Destino, memoria: Memoria, aoFechar: @escaping () -> Void) {
        self.destino = destino
        self.memoria = memoria
        self.aoFechar = aoFechar
        super.init(nibName: nil, bundle: nil)
    }

    required init?(coder: NSCoder) { return nil }

    override var prefersStatusBarHidden: Bool { true }

    private func botao(_ nome: String, _ simbolo: String?, _ fazer: @escaping (CompViewController) -> Void) -> UIButton {
        let botao = PainelViewController.botaoLeve(nome, simbolo)
        botao.addAction(UIAction { [weak self] _ in if let self { fazer(self) } }, for: .touchUpInside)
        return botao
    }

    /// Só o desenho; o nome fica para o VoiceOver.
    private func icone(_ nome: String, _ simbolo: String, _ fazer: @escaping (CompViewController) -> Void) -> UIButton {
        let novo = self.botao(nome, simbolo, fazer)
        novo.configuration?.attributedTitle = nil
        novo.configuration?.contentInsets = .init(top: 12, leading: 15, bottom: 12, trailing: 15)
        novo.accessibilityLabel = nome
        return novo
    }

    @objc private func abrirRecado() {
        if folha != nil { recado.numberOfLines = recado.numberOfLines == 1 ? 0 : 1 }
    }

    override func viewDidLoad() {
        super.viewDidLoad()
        overrideUserInterfaceStyle = .dark
        view.backgroundColor = .black
        PainelViewController.porFundo(em: view)
        let voltar = botao("Voltar", "chevron.left") { $0.dismiss(animated: true) }
        escolha.addAction(UIAction { [weak self] _ in self?.mostrar() }, for: .valueChanged)
        nome.textAlignment = .center
        nome.adjustsFontSizeToFitWidth = true
        nome.minimumScaleFactor = 0.7
        nome.translatesAutoresizingMaskIntoConstraints = false
        nome.setContentCompressionResistancePriority(.init(1), for: .horizontal)
        let vao = UIView()
        vao.setContentHuggingPriority(.init(1), for: .horizontal)
        recado.isUserInteractionEnabled = true
        recado.addGestureRecognizer(UITapGestureRecognizer(target: self, action: #selector(abrirRecado)))
        aplicar.addAction(UIAction { [weak self] _ in
            guard let self, let sugestao = self.sugestaoAberta else { return }
            aplicador.perguntar(sugestao, patente: destino == .apice ? qualPatente : nil)
        }, for: .touchUpInside)
        let topo = UIStackView(arrangedSubviews: [voltar, outraPatente, stack, escolha, vao, refazer, salvar, aplicar])
        topo.spacing = 8
        topo.addSubview(nome)
        topo.alignment = .center
        topo.heightAnchor.constraint(equalToConstant: 42).isActive = true
        recado.numberOfLines = 0
        recado.font = .preferredFont(forTextStyle: .footnote)
        recado.textColor = Cor.apagada
        recado.setContentHuggingPriority(.required, for: .vertical)
        let tudo = UIStackView(arrangedSubviews: [topo, recado, patentes, rolagem])
        tudo.axis = .vertical
        tudo.spacing = 6
        tudo.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(tudo)
        let area = view.safeAreaLayoutGuide
        // No meio da tela, mas nunca por cima dos botões.
        let noMeio = nome.centerXAnchor.constraint(equalTo: view.centerXAnchor)
        noMeio.priority = .defaultHigh
        NSLayoutConstraint.activate([
            noMeio,
            nome.centerYAnchor.constraint(equalTo: topo.centerYAnchor),
            nome.leadingAnchor.constraint(greaterThanOrEqualTo: vao.leadingAnchor),
            nome.trailingAnchor.constraint(lessThanOrEqualTo: vao.trailingAnchor),
            vao.heightAnchor.constraint(equalToConstant: 1),
            tudo.topAnchor.constraint(equalTo: area.topAnchor, constant: 6),
            tudo.leadingAnchor.constraint(equalTo: area.leadingAnchor, constant: 8),
            tudo.trailingAnchor.constraint(equalTo: area.trailingAnchor, constant: -8),
            tudo.bottomAnchor.constraint(equalTo: view.bottomAnchor),
        ])
        // O andar é perguntado quando a tela aparece.
        if destino == .exame { return limpar() }
        guard destino == .apice else { return montar(destino) }
        if let i = Self.patentes.firstIndex(where: { $0.nome == Self.patente }) { montar(.apice, patente: i) } else { perguntarAPatente() }
    }

    private func montarBotoes(_ opcoes: [Opcao], aoTocar: @escaping (Int) -> Void) -> UIView {
        let botoes = opcoes.enumerated().map { i, opcao -> UIButton in
            var forma = UIButton.Configuration.filled()
            forma.title = opcao.nome
            forma.subtitle = opcao.sobre
            forma.image = UIImage(systemName: opcao.simbolo)
            forma.imagePlacement = .leading
            forma.imagePadding = 12
            forma.titleAlignment = .center
            forma.baseForegroundColor = .white
            forma.baseBackgroundColor = Cor.vinho.withAlphaComponent(0.55)
            forma.background.strokeColor = Cor.vermelho
            forma.background.strokeWidth = 1
            forma.background.cornerRadius = 12
            let botao = UIButton(configuration: forma, primaryAction: UIAction { _ in aoTocar(i) })
            botao.setContentHuggingPriority(.init(1), for: .vertical)
            return botao
        }
        let fileiras = stride(from: 0, to: botoes.count, by: 2).map { i -> UIStackView in
            let fileira = UIStackView(arrangedSubviews: Array(botoes[i..<min(i + 2, botoes.count)]))
            fileira.distribution = .fillEqually
            fileira.spacing = 10
            return fileira
        }
        let tudo = UIStackView(arrangedSubviews: fileiras)
        tudo.axis = .vertical
        tudo.distribution = .fillEqually
        tudo.spacing = 10
        tudo.isLayoutMarginsRelativeArrangement = true
        tudo.directionalLayoutMargins = NSDirectionalEdgeInsets(top: 4, leading: 0, bottom: 24, trailing: 0)
        return tudo
    }

    override func viewDidAppear(_ animated: Bool) {
        super.viewDidAppear(animated)
        guard destino == .exame, !perguntou else { return }
        perguntou = true
        perguntarOAndar()
    }

    private func perguntarOAndar() {
        // O de antes, se ainda estiver sendo montado, não entra no jogo por baixo da pergunta.
        aplicarAoMontar = false
        let pergunta = UIAlertController(
            title: "Teste Shinobi",
            message: "Em que andar você está? Vazio usa o andar que o jogo informar.\n\n“Montar e aplicar” troca formação, talentos, tática e itens. Se algo for cobrado, para na hora.",
            preferredStyle: .alert)
        pergunta.addTextField { campo in
            campo.keyboardType = .numberPad
            campo.placeholder = "Andar"
        }
        let comecar = { [weak self, weak pergunta] (aplica: Bool) in
            guard let self else { return }
            // Só um número muito grande não cabe: o motor diz que esse andar não existe.
            let escrito = pergunta?.textFields?.first?.text ?? ""
            let andar = escrito.isEmpty ? 0 : Int(Int32(escrito) ?? .max)
            montar(.exame, patente: andar, deNovo: true)
            aplicarAoMontar = aplica
        }
        let tudo = UIAlertAction(title: "Montar e aplicar", style: .default) { _ in comecar(true) }
        pergunta.addAction(tudo)
        pergunta.preferredAction = tudo
        pergunta.addAction(UIAlertAction(title: "Só montar", style: .default) { _ in comecar(false) })
        pergunta.addAction(UIAlertAction(title: "Cancelar", style: .cancel) { [weak self] _ in
            guard let self, folha == nil, espera?.isValid != true else { return }
            if memoria.ultima("exame") == nil { dismiss(animated: true) } else { montar(.exame) }
        })
        present(pergunta, animated: true)
    }

    private func perguntarAPatente() {
        limpar()
        patentes.isHidden = false
        recado.text = "Teste do Ápice: qual é a sua patente?"
    }

    private func limpar() {
        espera?.invalidate()
        folha?.removeFromSuperview()
        folha = nil
        sugestoes = []
        [patentes, rolagem, outraPatente, stack, refazer, salvar, aplicar, escolha].forEach { $0.isHidden = true }
        escolha.removeAllSegments()
        nome.text = nil
        recado.isHidden = false
        recado.numberOfLines = 0
    }

    /// Abre a que está salva; só pede tudo ao jogo se não há nenhuma ou com `deNovo`.
    private func montar(_ destino: Destino, patente: Int = 0, deNovo: Bool = false) {
        limpar()
        self.destino = destino
        qualPatente = patente
        aplicarAoMontar = false
        escolhida = destino == .apice ? Self.patentes[patente] : Self.opcoes[destino.rawValue]
        nome.text = escolhida.nome
        rolagem.isHidden = false
        outraPatente.isHidden = destino != .apice && destino != .exame
        outraPatente.configuration?.attributedTitle = PainelViewController.negrito(destino == .exame ? "Outro andar" : "Outra patente", 13)
        stack.isHidden = destino != .pvp && destino != .stack
        stack.configuration?.attributedTitle = PainelViewController.negrito(destino == .pvp ? "Stack" : "PvP", 13)
        if destino == .apice { UserDefaults.standard.set(escolhida.nome, forKey: "patente") }
        if !deNovo, let salva = memoria.ultima(escolhida.arquivo) { return abrir(salva) }
        recado.text = demora
        en_montar_comp(Int32(Self.opcoes[destino.rawValue].aba), Int32(patente))
        espera = Timer.scheduledTimer(withTimeInterval: 0.2, repeats: true) { [weak self] relogio in
            guard let self else { return relogio.invalidate() }
            conferir()
        }
    }

    override func viewDidDisappear(_ animated: Bool) {
        super.viewDidDisappear(animated)
        // O compartilhar em tela cheia também passa por aqui.
        guard isBeingDismissed else { return }
        espera?.invalidate()
        aplicador.parar()
        aoFechar()
    }

    private func conferir() {
        guard let json = texto(en_comp()) else {
            recado.text = demora
            return
        }
        let resposta = try? JSONDecoder().decode(Resposta.self, from: Data(json.utf8))
        if let andamento = resposta?.andamento {
            recado.text = andamento
            return
        }
        espera?.invalidate()
        guard let resposta else {
            recado.text = "Não deu para ler a resposta do motor."
            return
        }
        abrir(resposta, nova: json)
    }

    /// `nova` é o JSON da que acabou de chegar do motor.
    private func abrir(_ resposta: Resposta, nova: String? = nil) {
        let aplica = aplicarAoMontar && nova != nil
        aplicarAoMontar = false
        guard let montagem = resposta.montagem, !montagem.sugestoes.isEmpty || montagem.evolucao != nil || montagem.padrao != nil else {
            let erro = resposta.erro ?? "Não deu para montar os times."
            // Recarregar e falhar não some com a que já estava salva.
            let salva = nova == nil ? nil : memoria.ultima(escolhida.arquivo)
            if let salva { abrir(salva) }
            recado.text = salva == nil ? erro : "\(erro) Esta é a última salva."
            recado.isHidden = false
            return
        }
        // No meio de uma luta o jogo não responde, e a comp sai de dados velhos: não troca a que está salva.
        if let nova, !en_numeros().em_luta { memoria.guardar(resposta, em: escolhida.arquivo, json: nova) }
        titulo = montagem.titulo
        imagens = (resposta.imagens ?? [:]).compactMapValues { UIImage(data: Data($0)) }
        sugestoes = montagem.sugestoes
        evolucao = montagem.evolucao
        padrao = montagem.padrao
        recado.text = montagem.aviso
        recado.isHidden = montagem.aviso == nil
        // Uma linha, para a formação caber na tela; um toque abre o resto.
        recado.numberOfLines = 1
        for (i, sugestao) in sugestoes.enumerated() {
            escolha.insertSegment(withTitle: "\(i + 1)º · \(sugestao.nota)", at: i, animated: false)
        }
        escolha.selectedSegmentIndex = 0
        escolha.isHidden = sugestoes.count < 2
        salvar.isHidden = false
        refazer.isHidden = false
        aplicar.isHidden = sugestaoAberta?.paraAplicar == nil
        mostrar()
        if aplica, let sugestaoAberta { aplicador.aplicarTudo(sugestaoAberta) }
    }

    private func mostrar() {
        folha?.removeFromSuperview()
        // A tela já tem o fundo; só o PNG leva o dele.
        guard let nova = novaFolha(naTela: true) else { return }
        nova.translatesAutoresizingMaskIntoConstraints = false
        rolagem.addSubview(nova)
        let conteudo = rolagem.contentLayoutGuide
        NSLayoutConstraint.activate([
            nova.topAnchor.constraint(equalTo: conteudo.topAnchor),
            nova.bottomAnchor.constraint(equalTo: conteudo.bottomAnchor),
            nova.leadingAnchor.constraint(equalTo: conteudo.leadingAnchor),
            nova.trailingAnchor.constraint(equalTo: conteudo.trailingAnchor),
            nova.widthAnchor.constraint(equalTo: rolagem.frameLayoutGuide.widthAnchor),
        ])
        rolagem.contentOffset = .zero
        folha = nova
    }

    private var sugestaoAberta: Sugestao? {
        sugestoes.indices.contains(escolha.selectedSegmentIndex) ? sugestoes[escolha.selectedSegmentIndex] : nil
    }

    private func novaFolha(naTela: Bool = false) -> FolhaDaComp? {
        if let evolucao { return FolhaDaComp(titulo, evolucao, imagens: imagens, naTela: naTela) }
        if let sugestaoAberta { return FolhaDaComp(titulo, sugestaoAberta, padrao, imagens: imagens, naTela: naTela) }
        return padrao.map { FolhaDaComp(titulo, $0, imagens: imagens, naTela: naTela) }
    }

    /// O PNG sai inteiro, com o mesmo tamanho em qualquer aparelho, mesmo que na tela precise rolar.
    private static func png(_ desenho: FolhaDaComp) -> Data {
        let largura: CGFloat = 800
        desenho.overrideUserInterfaceStyle = .dark
        desenho.backgroundColor = .black
        PainelViewController.porFundo(em: desenho)
        desenho.frame = CGRect(x: 0, y: 0, width: largura, height: 2000)
        desenho.layoutIfNeeded()
        let altura = desenho.systemLayoutSizeFitting(
            CGSize(width: largura, height: 0), withHorizontalFittingPriority: .required, verticalFittingPriority: .fittingSizeLevel
        ).height
        desenho.frame.size.height = altura.rounded(.up)
        desenho.layoutIfNeeded()
        let formato = UIGraphicsImageRendererFormat()
        formato.scale = 3
        formato.opaque = true
        return UIGraphicsImageRenderer(bounds: desenho.bounds, format: formato).pngData { contexto in
            desenho.layer.render(in: contexto.cgContext)
        }
    }

    private func compartilhar() {
        guard let desenho = novaFolha() else { return }
        let numero = !sugestoes.isEmpty ? "-\(escolha.selectedSegmentIndex + 1)" : ""
        let nome = "comp-\(escolhida.arquivo)\(numero)-build\(numeroDaBuild).png"
        let arquivo = FileManager.default.temporaryDirectory.appendingPathComponent(nome)
        guard (try? Self.png(desenho).write(to: arquivo)) != nil else { return }
        let envio = UIActivityViewController(activityItems: [arquivo], applicationActivities: nil)
        envio.popoverPresentationController?.sourceView = salvar
        present(envio, animated: true)
    }

    #if targetEnvironment(simulator)
    /// Desenha um time de exemplo, sem as imagens, para conferir a folha sem o jogo.
    static func provar(_ pasta: URL) {
        let elo = #"{"quem": "Gaara [Fifth Kazekage]", "habilidade": {"nome": "Enterro de areia", "icone": ""}, "depois": "Flutuação Alta"}"#
        let ninjas = zip(["Seu personagem", "Onoki [Third Tsuchikage]", "Gaara [Fifth Kazekage]", "Darui"], [2, 5, 8, 1]).map {
            #"{"id": 20, "nome": "\#($0)", "casa": \#($1), "retrato": ""}"#
        }
        let vez = #"{"nome": "Onoki [Third Tsuchikage]", "retrato": "", "esoterica": "Estilo de Partículas - Jutsu Desmantelamento Atômico", "rodadas": [1, 3, 5]}"#
        let talento = #"{"nome": "Jutsu Multiclones das Sombras", "icone": ""}"#
        let partes: [String] = [
            #"{"nota": 100, "perseguicoes_por_rodada": 6.5, "dano": [9, 88, 3], "times_do_ranking": 13, "observacao": "A nota conta dano e vida.", "placar": {"vitorias": 1, "com_os_atributos": 0, "times": [{"ninjas": ["Azure Fang", "Gaara [Fifth Kazekage]", "Darui", "Onoki"], "venceu": true}, {"ninjas": ["Scarlet Blaze", "Darui", "Onoki", "Guren"], "venceu": false}]}, "historico": {"recentes": [6, 10], "times": [{"ninjas": ["Onoki", "Gaara [Fifth Kazekage]", "Darui"], "lutas": [4, 6]}, {"ninjas": ["Guren", "Darui", "Onoki"], "lutas": [2, 4]}]}, "#,
            #""usados": [{"nome": "Gaara [Fifth Kazekage]", "times": 11}, {"nome": "Darui", "times": 6}], "ninjas": [\#(ninjas.joined(separator: ","))], "esotericas": [\#(vez), \#(vez), \#(vez)], "sobre_as_esotericas": "Não solte a de: Darui. O chakra rende mais nas outras.", "#,
            #""talentos": [\#(Array(repeating: talento, count: 5).joined(separator: ","))], "invocacao": \#(talento), "sobre_a_invocacao": "A que você tem equipada.", "#,
            #""tatica": "Formação do Lobo", "casas": ["+2540 vida +5% vida", "+1270 defesa +5% defesa", "+1270 ataque +5% ataque", "+1270 resistência +5% resistência", "+1270 ataque +5% ataque", "+1270 ninjutsu +5% ninjutsu", "+2540 vida +5% vida", "+1270 defesa +5% defesa", "+1270 ninjutsu +5% ninjutsu"], "sobre_a_tatica": "+12% de ataque, em média, em 4 casas", "sobre_a_ajuda": "A que mais rende hoje, no nível 4.", "ajuda_evoluir": {"nome": "Kotetsu", "icone": ""}, "sobre_evoluir": "Ela no nível 8 daria +20% de dano (hoje está no 1).", "ajuda": {"nome": "Onoki [The Third Tsuchikage]", "icone": ""}, "#,
            #""corrente": [\#(Array(repeating: elo, count: 7).joined(separator: ","))]}"#,
        ]
        let json = partes.joined()
        guard let sugestao = try? JSONDecoder().decode(Sugestao.self, from: Data(json.utf8)) else { return }
        try? png(FolhaDaComp("PvP", sugestao, imagens: [:])).write(to: pasta.appendingPathComponent("comp.png"))
        let time = #"["Azure Fang", "Onoki [Third Tsuchikage]", "Gaara [Fifth Kazekage]", "Darui"]"#
        let alvo = { (ganho: String) in #"{"nome": "Gaara [Fifth Kazekage]", "retrato": "", "origem": "Fragmentos nas instâncias de elite.", "ganho": "\#(ganho)", "motivo": "Em 9 times do ranking.", "time": \#(time)}"# }
        let lista = { (titulo: String, ganho: String) in #"{"titulo": "\#(titulo)", "sobre": "O número é o dano a mais do seu melhor time.", "alvos": [\#(alvo(ganho)), \#(alvo(ganho))]}"# }
        let principal = { (nome: String, atual: Bool, vence: Double) in #"{"nome": "\#(nome)", "retrato": "", "atual": \#(atual), "usam": 8, "vence": \#(vence)}"# }
        let listas = [lista("Para o PvP", "+12,4%"), lista("Para a Ilusão", "+142%"), lista("Para o PvE (chefes)", "+78%")].joined(separator: ",")
        let principais = [principal("Scarlet Blaze", false, 60.5), principal("Azure Fang", true, 50)].joined(separator: ",")
        let resgate = #"{"nome": "Gaara [Fifth Kazekage]", "retrato": "", "como": "Escolha em 2 pacotes 2026 Slot Machine Lucky Pack III: fica com 85 de 80 fragmentos.", "recruta": true, "ganho": 3.4}"#
        let invocacao = #"{"nome": "Serpent", "retrato": "", "como": "Escolha em Optional Summon Pack I: fica com 80 de 80 fragmentos.", "recruta": false, "ganho": 3.4}"#
        let evolucao = #"{"time_de_hoje": \#(time), "times": 50, "formacao": {"time": \#(time), "vence": 38.2}, "listas": [\#(listas)], "resgates": [\#(resgate)], "sobre_os_resgates": "Comece pelo primeiro: com o que está na sua bolsa já dá para recrutar.", "invocacoes": [\#(invocacao)], "sobre_as_invocacoes": "O número é quantas lutas a mais venceria em cada 100 no PvP do que com Lesma, a melhor que você já tem.", "principais": [\#(principais)], "sobre_o_principal": "Vale testar Scarlet Blaze."}"#
        if let evolucao = try? JSONDecoder().decode(Evolucao.self, from: Data(evolucao.utf8)) {
            try? png(FolhaDaComp("Evoluir", evolucao, imagens: [:])).write(to: pasta.appendingPathComponent("comp-evoluir.png"))
        }
        let usado = #"{"nome": "Kakuzu [Earth Grudge Fear]", "retrato": "", "onde": "Age em 1º (16), 2º (8). Casa mais usada: na frente em cima (7).", "tem": true, "times": 24, "no_topo": 10}"#
        let falta = #"{"nome": "Sasuke [Susano'o]", "retrato": "", "onde": "Age em 1º (4), 2º (3), 3º (1). Casa mais usada: na frente embaixo (2).", "tem": false, "times": 8, "no_topo": 6}"#
        let ordem = #"{"quem": "Kakuzu 16, Sasuke 4, Pain - Tendo 3", "onde": "Fica na frente 22, no meio 3."}"#
        let plano = #"{"resumo": "Comece pelo 1: é o que mais dá 1º ataque (+212) com o que já está na sua bolsa.", "objetivo": {"resumo": "Para brigar com os 10 times logo acima de você no ranking geral: suba em Gaara, 1º do seu time a atacar, runas de Iniciativa até o nível 6, magatamas até o nível 7 e encantamento da cabeça até o nível 12.", "sobre": "Seu nível mais baixo hoje → o nível em que colocar as peças, que é o que metade dos 10 times logo acima de você no ranking geral já usa em cada vez de atacar.", "alvos": [{"nome": "Gaara", "imagem": "", "texto": "Foque aqui primeiro. Faltam 3 metas", "foco": true, "metas": [{"nome": "Runas de Iniciativa", "imagem": "", "hoje": 3, "meta": 6, "faltam": "cabeça 3/5, arma 3 e acessório 3"}, {"nome": "Magatamas", "imagem": "", "hoje": 4, "meta": 7, "faltam": "cabeça 4/6, arma 4 e acessório 4"}, {"nome": "Encantamento da cabeça", "imagem": "", "hoje": 8, "meta": 12, "faltam": "cabeça 8"}, {"nome": "Refino", "imagem": "", "hoje": 9, "meta": 9, "faltam": ""}]}, {"nome": "Mei Terumi", "imagem": "", "texto": "Faltam 2 metas", "foco": false, "metas": [{"nome": "Runas de Iniciativa", "imagem": "", "hoje": 0, "meta": 5, "faltam": "cabeça vazio, arma vazio e acessório 4"}, {"nome": "Magatamas", "imagem": "", "hoje": 5, "meta": 6, "faltam": "cabeça 5, arma 5 e acessório 5"}, {"nome": "Encantamento da cabeça", "imagem": "", "hoje": 10, "meta": 10, "faltam": ""}, {"nome": "Refino", "imagem": "", "hoje": 8, "meta": 8, "faltam": ""}]}, {"nome": "Seu personagem", "imagem": "", "texto": "Falta 1 meta", "foco": false, "metas": [{"nome": "Runas de Iniciativa", "imagem": "", "hoje": 5, "meta": 5, "faltam": ""}, {"nome": "Magatamas", "imagem": "", "hoje": 6, "meta": 6, "faltam": ""}, {"nome": "Encantamento da cabeça", "imagem": "", "hoje": 9, "meta": 9, "faltam": ""}, {"nome": "Refino", "imagem": "", "hoje": 7, "meta": 8, "faltam": "cabeça 7, arma 7 e acessório 7"}]}, {"nome": "Danzo Shimura", "imagem": "", "texto": "Tudo na meta", "foco": false, "metas": [{"nome": "Runas de Iniciativa", "imagem": "", "hoje": 4, "meta": 4, "faltam": ""}, {"nome": "Magatamas", "imagem": "", "hoje": 5, "meta": 5, "faltam": ""}, {"nome": "Encantamento da cabeça", "imagem": "", "hoje": 7, "meta": 6, "faltam": ""}, {"nome": "Refino", "imagem": "", "hoje": 7, "meta": 7, "faltam": ""}]}]}, "focos": [{"quando": "agora", "titulo": "Evolua a Ajuda Ninja", "imagem": "", "ganho": "+212", "sobre": "Gasta 146 de 150 Poções de Treino.", "passos": [{"imagem": "", "nome": "Mei Terumi", "texto": "nível 3 nó 2 → nível 4 nó 6", "ganho": "+94"}]}, {"quando": "agora", "titulo": "Suba as Runas de Iniciativa", "imagem": "", "ganho": "+75", "sobre": "Use as runas de Iniciativa que estão na bolsa.", "passos": [{"imagem": "", "nome": "Troque: cabeça de seu personagem", "texto": "nível 2 → a de nível 5 da bolsa", "ganho": "+65"}]}, {"quando": "juntar", "titulo": "Suba os Pergaminhos Secretos", "imagem": "", "ganho": "+18", "sobre": "Falta juntar 3 Elixires de Mantra.", "passos": [{"imagem": "", "nome": "Detonação", "texto": "nível 2 → nível 3", "ganho": "+18"}]}, {"quando": "outros", "titulo": "Refine os equipamentos", "imagem": "", "ganho": "", "sobre": "A peça mais fraca que cada runa sua refina.", "passos": [{"imagem": "", "nome": "armadura de Kakuzu", "texto": "nível 5 → nível 6", "ganho": ""}]}], "avisos": ["Abra a tela do Pergaminho Secreto no jogo e monte de novo."]}"#
        let padrao = #"{"times": 50, "ninjas": [\#(usado), \#(falta), \#(usado)], "stack": [\#(ordem)], "alocar": \#(plano)}"#
        let lido = try? JSONDecoder().decode(Padrao.self, from: Data(padrao.utf8))
        if let padrao = lido {
            try? png(FolhaDaComp("Stack", padrao, imagens: [:])).write(to: pasta.appendingPathComponent("comp-stack.png"))
        }
        let memoria = Memoria()
        UserDefaults.standard.set("Chunin", forKey: "patente")
        if let evolucao = try? JSONDecoder().decode(Evolucao.self, from: Data(evolucao.utf8)) {
            let montagem = Resposta.Montagem(titulo: "Evoluir", aviso: nil, sugestoes: [], evolucao: evolucao, padrao: nil)
            memoria.guardar(Resposta(andamento: nil, erro: nil, montagem: montagem, imagens: nil), em: "evoluir")
        }
        for arquivo in [arquivoDoPvP, "apice-chunin"] {
            let montagem = Resposta.Montagem(titulo: "PvP", aviso: "Mesmos ninjas que o 3º do ranking, que usa o seu principal. Mais usados em 50 times do ranking: Kakuzu 24 (você tem), Sasuke 8 (falta), Pain - Tendo 7 (falta), Onoki 6 (você tem), Gaara 5 (você tem).", sugestoes: [sugestao], evolucao: nil, padrao: arquivo == arquivoDoPvP ? lido : nil)
            memoria.guardar(Resposta(andamento: nil, erro: nil, montagem: montagem, imagens: nil), em: arquivo)
        }
        let agora = Date().timeIntervalSince1970
        let eventos = [Evento(nome: "Evento Kurama", abre: agora + 2520, fecha: agora + 4000), Evento(nome: "Base Ninja", abre: agora - 60, fecha: agora + 9000),
                       Evento(nome: "Guerra dos Clãs", abre: agora + 9000, fecha: agora + 12000), Evento(nome: "Chefe do Mundo", abre: agora + 90000, fecha: agora + 93000),
                       Evento(nome: "Roleta da Sorte", abre: agora - 90000, fecha: agora + 600_000)]
        UserDefaults.standard.set(try? JSONEncoder().encode(eventos), forKey: "agenda-0")
        let troca = UIViewController()
        troca.view.frame = CGRect(x: 0, y: 0, width: 852, height: 393)
        QuadroDaTroca(em: troca.view).mostrar(.init(andamento: nil, feito: "", erro: nil, parou: "Uma luta abriu antes do fim.", partes: [
            .init(nome: "Formação", como: "certo", texto: ""), .init(nome: "Talentos", como: "certo", texto: ""),
            .init(nome: "Tática", como: "certo", texto: "Formação do Lobo"),
            .init(nome: "Ajuda ninja", como: "falhou", texto: "O jogo recusou: não pode"),
            .init(nome: "Equipamentos", como: "confira", texto: ""), .init(nome: "Assist Links", como: "faltou", texto: ""),
            .init(nome: "Tesouros", como: "faltou", texto: ""),
        ]))
        let telas: [(String, UIViewController)] = [
            ("troca.png", troca),
            ("painel.png", PainelViewController(memoria: memoria) { _ in }),
            ("comp-escolha.png", CompViewController(.pvp, memoria: memoria) {}),
            ("agenda.png", AgendaViewController()),
        ]
        for (nome, tela) in telas {
            tela.view.frame = CGRect(x: 0, y: 0, width: 852, height: 393)
            tela.view.layoutIfNeeded()
            let imagem = UIGraphicsImageRenderer(bounds: tela.view.bounds).pngData { tela.view.layer.render(in: $0.cgContext) }
            try? imagem.write(to: pasta.appendingPathComponent(nome))
        }
    }
    #endif
}

/// Cores que dizem o que é cada coisa na folha da comp; o resto usa as de `Cor`.
private enum Tinta {
    static let laranja = UIColor(red: 1, green: 0.55, blue: 0.13, alpha: 1)
    static let dourado = UIColor(red: 1, green: 0.80, blue: 0.30, alpha: 1)
    static let azul = UIColor(red: 0.27, green: 0.62, blue: 1, alpha: 1)
    static let ciano = UIColor(red: 0.22, green: 0.78, blue: 0.80, alpha: 1)
    static let roxo = UIColor(red: 0.66, green: 0.46, blue: 1, alpha: 1)
    static let escuro = UIColor(red: 0.06, green: 0.02, blue: 0.03, alpha: 1)

    static func doEstado(_ nome: String) -> UIColor {
        switch nome {
        case "Repulsa": return laranja
        case "Flutuação Baixa": return azul
        case "Flutuação Alta": return ciano
        case "Queda": return roxo
        default: return dourado
        }
    }
}

/// "Gaara [Fifth Kazekage]" vira o nome e a versão.
private func separar(_ nome: String) -> (String, String) {
    guard let corte = nome.range(of: " [") else { return (nome, "") }
    return (String(nome[..<corte.lowerBound]), "[" + String(nome[corte.upperBound...]))
}

/// As nove casas em perspectiva, com quem fica em cada uma e o bônus da tática.
private final class Tabuleiro: UIView {
    private let ninjas: [CompViewController.Sugestao.Membro]
    private let bonus: [String]
    private let imagens: [String: UIImage]

    init(_ ninjas: [CompViewController.Sugestao.Membro], _ bonus: [String], _ imagens: [String: UIImage], altura: CGFloat = 0.86) {
        self.ninjas = ninjas
        self.bonus = bonus
        self.imagens = imagens
        super.init(frame: .zero)
        backgroundColor = .clear
        isOpaque = false
        contentMode = .redraw
        heightAnchor.constraint(equalTo: widthAnchor, multiplier: altura).isActive = true
    }

    required init?(coder: NSCoder) { return nil }

    /// O canto da coluna `u` com a fileira `v`, de 0 a 3. As fileiras de baixo ficam mais perto e maiores.
    private func ponto(_ u: CGFloat, _ v: CGFloat) -> CGPoint {
        let area = bounds.insetBy(dx: 15, dy: 2)
        let perto = v / 3
        let recuo = area.width * 0.09 * (1 - perto)
        let largura = area.width - 2 * recuo
        let descida = 0.88 * perto + 0.12 * perto * perto
        return CGPoint(x: area.minX + recuo + largura * u / 3, y: area.minY + area.height * descida)
    }

    override func draw(_ rect: CGRect) {
        for numero in 0..<9 { casa(numero) }
        deLado("Retaguarda", x: 7, angulo: -.pi / 2)
        deLado("Frente", x: bounds.width - 7, angulo: .pi / 2)
    }

    private func casa(_ numero: Int) {
        let u = CGFloat(numero % 3), v = CGFloat(numero / 3)
        let ordem = ninjas.firstIndex { $0.casa == numero }
        var cor = Cor.borda
        if let ordem {
            cor = ninjas[ordem].nome == "Seu personagem" ? .white : Cor.vermelho
        }
        let folga: CGFloat = 0.025
        let chao = UIBezierPath()
        chao.move(to: ponto(u + folga, v + folga))
        chao.addLine(to: ponto(u + 1 - folga, v + folga))
        chao.addLine(to: ponto(u + 1 - folga, v + 1 - folga))
        chao.addLine(to: ponto(u + folga, v + 1 - folga))
        chao.close()
        Cor.campo.setFill()
        chao.fill()
        cor.setStroke()
        chao.lineWidth = ordem == nil ? 1 : 1.8
        chao.stroke()

        let alto = ponto(u, v).y + 5, baixo = ponto(u, v + 1).y - 4
        let meio = ponto(u + 0.5, v + 0.5).x
        let largura = ponto(u + 1, v).x - ponto(u, v).x - 6
        let selos = bonus.indices.contains(numero) ? Self.partes(bonus[numero]) : []
        guard let ordem else {
            let inicio = (alto + baixo) / 2 + CGFloat(selos.count) * 6.5
            return empilhar(selos, meio, inicio, largura)
        }
        let ninja = ninjas[ordem]
        let (nome, versao) = separar(ninja.nome)
        let letras: CGFloat = versao.isEmpty ? 12 : 20
        let altura = baixo - alto - letras
        let lado = min(altura * 1.1, largura)
        let quadro = CGRect(x: meio - lado / 2, y: alto, width: lado, height: lado / 1.1)
        retrato(ninja, quadro, cor)
        empilhar(selos, meio, quadro.maxY - 1, largura)
        Self.escrever(nome, 9, .bold, .white, CGRect(x: meio - largura / 2, y: baixo - letras, width: largura, height: 11))
        if !versao.isEmpty {
            Self.escrever(versao, 7.5, .regular, Cor.apagada, CGRect(x: meio - largura / 2, y: baixo - 9.5, width: largura, height: 9.5))
        }
        let bola = CGRect(x: quadro.minX - 6, y: quadro.minY - 2, width: 17, height: 17)
        cor.setFill()
        UIBezierPath(ovalIn: bola).fill()
        Self.escrever("\(ordem + 1)", 11, .heavy, cor == .white ? .black : .white, bola)
    }

    private func retrato(_ ninja: CompViewController.Sugestao.Membro, _ quadro: CGRect, _ cor: UIColor) {
        let borda = UIBezierPath(roundedRect: quadro, cornerRadius: 6)
        Tinta.escuro.setFill()
        borda.fill()
        if let imagem = imagens[ninja.retrato], let tela = UIGraphicsGetCurrentContext() {
            tela.saveGState()
            borda.addClip()
            // Inteiro no quadro, sem esticar.
            let escala = min(quadro.width / imagem.size.width, quadro.height / imagem.size.height)
            let tamanho = CGSize(width: imagem.size.width * escala, height: imagem.size.height * escala)
            imagem.draw(in: CGRect(x: quadro.midX - tamanho.width / 2, y: quadro.maxY - tamanho.height, width: tamanho.width, height: tamanho.height))
            tela.restoreGState()
        }
        cor.setStroke()
        borda.lineWidth = 1.5
        borda.stroke()
    }

    /// Os bônus de uma casa, um por selo, de baixo para cima.
    private func empilhar(_ selos: [String], _ meio: CGFloat, _ base: CGFloat, _ largura: CGFloat) {
        for (i, texto) in selos.reversed().enumerated() {
            let vida = texto.hasSuffix("Vida")
            let cor = vida ? Cor.vermelho : (texto.hasSuffix("Ninjutsu") ? Tinta.azul : Cor.apagada)
            let inteiro = vida ? "♥ " + texto : texto
            let fonte = UIFont.systemFont(ofSize: 8, weight: .bold)
            let medida = (inteiro as NSString).size(withAttributes: [.font: fonte]).width + 10
            let tamanho = min(medida, largura)
            let selo = CGRect(x: meio - tamanho / 2, y: base - 12 - CGFloat(i) * 13, width: tamanho, height: 12)
            let forma = UIBezierPath(roundedRect: selo, cornerRadius: 6)
            Tinta.escuro.withAlphaComponent(0.88).setFill()
            forma.fill()
            cor.setStroke()
            forma.lineWidth = 0.8
            forma.stroke()
            Self.escrever(inteiro, 8, .bold, .white, selo.insetBy(dx: 4, dy: 0))
        }
    }

    /// "+1270 ataque +5% vida" vira dois.
    private static func partes(_ bonus: String) -> [String] {
        let pedacos = bonus.components(separatedBy: "+").map { $0.trimmingCharacters(in: .whitespaces) }
        return pedacos.filter { !$0.isEmpty }.map { "+" + $0.capitalized }
    }

    private func deLado(_ texto: String, x: CGFloat, angulo: CGFloat) {
        guard let tela = UIGraphicsGetCurrentContext() else { return }
        tela.saveGState()
        tela.translateBy(x: x, y: bounds.midY)
        tela.rotate(by: angulo)
        Self.escrever(texto, 9, .semibold, Cor.apagada, CGRect(x: -60, y: -6, width: 120, height: 12))
        tela.restoreGState()
    }

    /// Uma linha no meio do quadro, menor se não couber.
    private static func escrever(_ texto: String, _ tamanho: CGFloat, _ peso: UIFont.Weight, _ cor: UIColor, _ quadro: CGRect) {
        let inteiro = texto as NSString
        var fonte = UIFont.systemFont(ofSize: tamanho, weight: peso)
        let largura = inteiro.size(withAttributes: [.font: fonte]).width
        if largura > quadro.width { fonte = .systemFont(ofSize: tamanho * quadro.width / largura, weight: peso) }
        let atributos: [NSAttributedString.Key: Any] = [.font: fonte, .foregroundColor: cor]
        let medida = inteiro.size(withAttributes: atributos)
        inteiro.draw(at: CGPoint(x: quadro.midX - medida.width / 2, y: quadro.midY - medida.height / 2), withAttributes: atributos)
    }
}

/// Um time desenhado: a formação à esquerda; os talentos, a maior corrente e os números à direita.
private final class FolhaDaComp: UIView {
    private let imagens: [String: UIImage]
    /// Na tela a formação cabe sem rolar e os detalhes abrem com um toque; no PNG sai tudo.
    private let naTela: Bool

    /// No PvP, o `padrao` traz os ninjas mais usados do ranking.
    init(_ titulo: String, _ sugestao: CompViewController.Sugestao, _ padrao: CompViewController.Padrao? = nil, imagens: [String: UIImage], naTela: Bool = false) {
        self.imagens = imagens
        self.naTela = naTela
        super.init(frame: .zero)
        montar(titulo, ladoEsquerdo(sugestao) + (padrao.map { [usados($0)] } ?? []), ladoDireito(sugestao))
    }

    init(_ titulo: String, _ evolucao: CompViewController.Evolucao, imagens: [String: UIImage], naTela: Bool = false) {
        self.imagens = imagens
        self.naTela = naTela
        super.init(frame: .zero)
        montar(titulo, [hoje(evolucao)] + evolucao.listas.prefix(2).map(alvos), evolucao.listas.dropFirst(2).map(alvos) + [
            resgates("Qual ninja pegar no baú e pacote", evolucao.sobreOsResgates, evolucao.resgates),
            resgates("Qual invocação pegar no baú e pacote", evolucao.sobreAsInvocacoes, evolucao.invocacoes),
            principais(evolucao),
        ])
    }

    init(_ titulo: String, _ padrao: CompViewController.Padrao, imagens: [String: UIImage], naTela: Bool = false) {
        self.imagens = imagens
        self.naTela = naTela
        super.init(frame: .zero)
        let plano = padrao.alocar
        let deQuando = { (quando: CompViewController.Padrao.Plano.Foco.Quando) in plano?.focos.filter { $0.quando == quando } ?? [] }
        montar(titulo, facaAgora(plano, deQuando(.agora)) + avisos(plano),
               focos("Depois, junte isto", "", deQuando(.juntar)) + focos("Também ajuda", "não dá 1º ataque", deQuando(.outros)) + [metas(padrao)],
               topo: plano.map(objetivo) ?? [])
    }

    private func montar(_ titulo: String, _ aEsquerda: [UIView], _ aDireita: [UIView], topo: [UIView] = []) {
        let esquerda = coluna(aEsquerda, 8)
        let direita = coluna(aDireita, 8)
        let lados = UIStackView(arrangedSubviews: [esquerda, direita])
        lados.spacing = 10
        lados.alignment = .top
        let tudo = coluna((naTela ? [] : [cabecalho(titulo)]) + topo + [lados], 10)
        tudo.translatesAutoresizingMaskIntoConstraints = false
        addSubview(tudo)
        NSLayoutConstraint.activate([
            tudo.topAnchor.constraint(equalTo: topAnchor, constant: naTela ? 2 : 14),
            tudo.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -14),
            tudo.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 12),
            tudo.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -12),
            esquerda.widthAnchor.constraint(equalTo: tudo.widthAnchor, multiplier: 0.46),
        ])
    }

    required init?(coder: NSCoder) { return nil }

    // MARK: Partes da folha

    private func cabecalho(_ titulo: String) -> UIView {
        let marca = letra("Eclipse Ninja", 12, peso: .semibold, cor: Cor.apagada)
        apertar(marca)
        return linha([letra(titulo, 24, peso: .bold), marca])
    }

    /// "Gaara [Fifth Kazekage]" sem a versão, para um time caber em uma linha.
    private func resumo(_ time: [String]) -> String {
        time.map { separar($0).0 }.joined(separator: ", ")
    }

    private func emTimes(_ quantos: Int) -> String {
        switch quantos {
        case 0: return "Nenhum time do ranking usa."
        case 1: return "Em 1 time do ranking."
        default: return "Em \(quantos) times do ranking."
        }
    }

    private func diferenca(_ valor: Double) -> String {
        (valor < 0 ? "-" : "+") + decimal(abs(valor))
    }

    private func decimal(_ valor: Double) -> String {
        String(format: "%.1f", valor).replacingOccurrences(of: ".", with: ",")
    }

    private func resgates(_ titulo: String, _ sobre: String, _ resgates: [CompViewController.Evolucao.Resgate]) -> UIView {
        let linhas = resgates.enumerated().map { i, resgate -> UIView in
            let ganho = letra(diferenca(resgate.ganho) + "%", 17, peso: .black, cor: Cor.viva)
            apertar(ganho)
            let recruta = letra("Já dá para recrutar", 10, peso: .bold, cor: Tinta.ciano)
            var partes = [letra(resgate.nome, 12, peso: .bold), letra(resgate.como, 10, cor: Cor.apagada)]
            if resgate.recruta { partes.append(recruta) }
            let textos = coluna(partes, 1)
            return linha([numero(i + 1), figura(resgate.retrato, 38, redonda: true), textos, ganho])
        }
        return painel(titulo, [letra(sobre, 11)] + linhas)
    }

    private func alvos(_ lista: CompViewController.Evolucao.Lista) -> UIView {
        let linhas = lista.alvos.enumerated().map { i, alvo -> UIView in
            let ganho = letra(alvo.ganho, 17, peso: .black, cor: Cor.viva)
            apertar(ganho)
            let textos = coluna([
                letra(alvo.nome, 12, peso: .bold),
                letra("\(alvo.motivo) \(alvo.origem)", 10, cor: Cor.apagada),
                letra("Time: \(resumo(alvo.time))", 10),
            ], 1)
            return linha([numero(i + 1), figura(alvo.retrato, 38, redonda: true), textos, ganho])
        }
        return painel(lista.titulo, [letra(lista.sobre, 11)] + linhas)
    }

    private func principais(_ evolucao: CompViewController.Evolucao) -> UIView {
        let linhas = evolucao.principais.map { principal -> UIView in
            let vence = letra("\(decimal(principal.vence))%", 15, peso: .black, cor: Cor.viva)
            apertar(vence)
            let nome = principal.nome + (principal.atual ? " (o seu)" : "")
            let textos = coluna([
                letra(nome, 12, peso: .bold, cor: principal.atual ? Tinta.ciano : .white),
                letra(emTimes(principal.usam), 10, cor: Cor.apagada),
            ], 1)
            return linha([figura(principal.retrato, 32, redonda: true), textos, vence])
        }
        let legenda = letra("Quanto venceria com os mesmos ninjas da sua comp do PvP, trocando só o personagem.", 10, cor: Cor.apagada)
        return painel("Seu personagem principal", [letra(evolucao.sobreOPrincipal, 11), legenda] + linhas)
    }

    // MARK: Ninjas mais usados

    private func noTopo(_ quantos: Int) -> String {
        quantos == 0 ? "Nenhum entre os 10 primeiros." : quantos == 1 ? "1 entre os 10 primeiros." : "\(quantos) entre os 10 primeiros."
    }

    // MARK: Stack

    private func secao(_ titulo: String, _ sobre: String) -> UIView {
        let nome = letra(titulo, 15, peso: .bold)
        apertar(nome)
        return linha([nome, letra(sobre, 10.5, cor: Cor.apagada)])
    }

    private func destacar(_ cartao: UIView) -> UIView {
        cartao.layer.borderWidth = 2
        cartao.layer.borderColor = Cor.viva.cgColor
        return cartao
    }

    /// A frase do que fazer e, dois por linha, os quatro na ordem de ataque.
    private func objetivo(_ plano: CompViewController.Padrao.Plano) -> [UIView] {
        let frase = coluna([letra(plano.objetivo?.resumo ?? plano.resumo, 14, peso: .semibold)], 0)
        frase.isLayoutMarginsRelativeArrangement = true
        frase.directionalLayoutMargins = NSDirectionalEdgeInsets(top: 10, leading: 14, bottom: 10, trailing: 14)
        frase.backgroundColor = Cor.vinho.withAlphaComponent(0.75)
        frase.layer.cornerRadius = 14
        frase.layer.borderWidth = 1
        frase.layer.borderColor = Cor.viva.withAlphaComponent(0.6).cgColor
        guard let objetivo = plano.objetivo else { return [frase] }
        let cartoes = objetivo.alvos.enumerated().map { i, alvo in cartao(alvo, i + 1) }
        let pares = stride(from: 0, to: cartoes.count, by: 2).map { i -> UIView in
            let par = UIStackView(arrangedSubviews: Array(cartoes[i..<min(i + 2, cartoes.count)]))
            par.spacing = 10
            par.distribution = .fillEqually
            return par
        }
        return [frase, secao("Seu objetivo", objetivo.sobre)] + pares
    }

    private func cartao(_ alvo: CompViewController.Padrao.Plano.Objetivo.Alvo, _ vez: Int) -> UIView {
        let textos = coluna([letra(alvo.nome, 13, peso: .bold), letra(alvo.texto, 10.5, cor: Cor.apagada)], 1)
        let cartao = painel(linha([numero(vez, "º"), figura(alvo.imagem, 40, redonda: true), textos]), alvo.metas.map(nivel))
        return alvo.foco ? destacar(cartao) : cartao
    }

    private func nivel(_ nivel: CompViewController.Padrao.Plano.Objetivo.Alvo.Nivel) -> UIView {
        let pronto = nivel.faltam.isEmpty
        let valores = letra(pronto ? "nível \(nivel.hoje) ✓" : "nível \(nivel.hoje) → \(nivel.meta)", 12, peso: .heavy, cor: pronto ? Tinta.ciano : Cor.viva)
        apertar(valores)
        let onde = letra(pronto ? "Na meta, que é o nível \(nivel.meta)" : "Coloque no nível \(nivel.meta): \(nivel.faltam)", 10, cor: Cor.apagada)
        return linha([figura(nivel.imagem, 24, redonda: false), coluna([letra(nivel.nome, 11, peso: .semibold), onde], 1), valores])
    }

    /// Numerados: o primeiro é por onde começar.
    private func facaAgora(_ plano: CompViewController.Padrao.Plano?, _ agora: [CompViewController.Padrao.Plano.Foco]) -> [UIView] {
        // Sem o objetivo, esta frase já está no topo.
        var frase: [UIView] = []
        if let plano, plano.objetivo != nil { frase.append(letra(plano.resumo, 11)) }
        guard !agora.isEmpty else { return frase }
        let cartoes = agora.enumerated().map { i, foco -> UIView in
            let pronto = cartao(foco, i + 1)
            return i == 0 ? destacar(pronto) : pronto
        }
        return [secao("Faça agora", "o número é o 1º ataque que ganha")] + frase + cartoes
    }

    private func focos(_ titulo: String, _ sobre: String, _ quais: [CompViewController.Padrao.Plano.Foco]) -> [UIView] {
        quais.isEmpty ? [] : [secao(titulo, sobre)] + quais.map { cartao($0, nil) }
    }

    private func cartao(_ foco: CompViewController.Padrao.Plano.Foco, _ posicao: Int?) -> UIView {
        let ganho = letra(foco.ganho, 19, peso: .black, cor: Cor.viva)
        apertar(ganho)
        let textos = coluna([letra(foco.titulo, 13, peso: .bold), letra(foco.sobre, 10.5, cor: Cor.apagada)], 1)
        let topo = linha((posicao.map { [numero($0)] } ?? []) + [figura(foco.imagem, 42, redonda: false), textos, ganho])
        let passos = foco.passos.map { passo -> UIView in
            let ganho = letra(passo.ganho, 12, peso: .heavy, cor: Tinta.ciano)
            apertar(ganho)
            let textos = coluna([letra(passo.nome, 11.5, peso: .semibold), letra(passo.texto, 10, cor: Cor.apagada)], 1)
            return linha([figura(passo.imagem, 30, redonda: true), textos, ganho])
        }
        return painel(topo, passos)
    }

    private func avisos(_ plano: CompViewController.Padrao.Plano?) -> [UIView] {
        guard let avisos = plano?.avisos, !avisos.isEmpty else { return [] }
        return [painel("O que faltou ver", avisos.map { letra("• " + $0, 10.5, cor: Cor.apagada) })]
    }

    private func metas(_ padrao: CompViewController.Padrao) -> UIView {
        let linhas = padrao.stack.map { meta in
            coluna([letra(meta.quem, 11.5, peso: .bold), letra(meta.onde, 10, cor: Cor.apagada)], 1)
        }
        let sobre = letra(linhas.isEmpty ? "Precisa de pelo menos 10 times do ranking com os atributos."
            : "Upar está em ordem: primeiro o ninja a que mais falta. Cada trio de números: metade do ranking / 75% / 90%.", 11)
        return painel("Stack", [sobre] + linhas)
    }

    private func usados(_ padrao: CompViewController.Padrao) -> UIView {
        let linhas = padrao.ninjas.enumerated().map { i, ninja -> UIView in
            let times = letra("\(ninja.times) de \(padrao.times)", 14, peso: .black, cor: Cor.viva)
            apertar(times)
            let tem = letra(ninja.tem ? "Você tem" : "Falta", 10, peso: .bold, cor: ninja.tem ? Tinta.ciano : Cor.vermelho)
            let textos = coluna([letra(ninja.nome, 12, peso: .bold), letra("\(noTopo(ninja.noTopo)) \(ninja.onde)", 10, cor: Cor.apagada), tem], 1)
            return linha([numero(i + 1), figura(ninja.retrato, 38, redonda: true), textos, times])
        }
        return painel("Ninjas mais usados", linhas)
    }

    private func hoje(_ evolucao: CompViewController.Evolucao) -> UIView {
        var partes = [
            letra(evolucao.timeDeHoje.joined(separator: ", "), 11, peso: .bold),
            letra("É a mesma da aba PvP, e a régua desta tela: os \(evolucao.times) times do ranking foram fortalecidos até ela vencer perto de 50%. "
                + "Acima disso é melhor que ela.", 10.5, cor: Cor.apagada),
        ]
        if let formacao = evolucao.formacao {
            partes.append(letra("A que está no jogo agora venceria \(decimal(formacao.vence))%: \(resumo(formacao.time)).", 11))
        }
        return painel("Sua comp do PvP", partes)
    }

    private func confrontos(_ placar: CompViewController.Sugestao.Placar) -> [UIView] {
        let valor = letra("\(placar.vitorias) de \(placar.times.count)", 24, peso: .black, cor: Cor.viva)
        apertar(valor)
        var tudo: [UIView] = [linha([valor, letra("times do ranking vencidos, em força igual", 11)])]
        if let hoje = placar.comOsAtributos {
            tudo.append(letra("Hoje, com os atributos de cada um: \(hoje) de \(placar.times.count).", 10.5, cor: Cor.apagada))
        }
        return tudo
    }

    /// De quem ganha e para quem perde.
    private func rivais(_ placar: CompViewController.Sugestao.Placar) -> [UIView] {
        var tudo: [UIView] = []
        for (venceu, nome, cor) in [(true, "Ganha de", Tinta.ciano), (false, "Perde para", Cor.vermelho)] {
            let times = placar.times.filter { $0.venceu == venceu }
            // Todos no mesmo lado: o número já diz tudo.
            if !times.isEmpty, times.count < placar.times.count {
                tudo.append(letra(nome, 10.5, peso: .heavy, cor: cor))
                tudo += times.map { letra("• " + resumo($0.ninjas), 10) }
            }
        }
        return tudo
    }

    private func historico(_ lutas: CompViewController.Sugestao.Historico) -> [UIView] {
        let par = { (lutas: [Int]) in lutas.count == 2 ? "\(lutas[0]) de \(lutas[1])" : "" }
        var tudo: [UIView] = []
        if lutas.recentes.last ?? 0 > 0 {
            let valor = letra(par(lutas.recentes), 24, peso: .black, cor: Cor.viva)
            apertar(valor)
            tudo.append(linha([valor, letra("vencidas nas últimas lutas", 11)]))
        } else {
            tudo.append(letra("Nenhuma luta anotada aqui ainda. O app anota cada uma sozinho.", 10.5, cor: Cor.apagada))
        }
        tudo += lutas.times.map { time -> UIView in
            let quantas = letra(par(time.lutas), 11, peso: .bold)
            apertar(quantas)
            return linha([letra(resumo(time.ninjas), 10.5), quantas])
        }
        return tudo
    }

    private func ladoEsquerdo(_ sugestao: CompViewController.Sugestao) -> [UIView] {
        let ordem = letra("O número é a ordem de ação. A direita é a frente.", 10, cor: Cor.apagada)
        var paineis: [UIView] = []
        if naTela {
            let nome = letra("Formação", 14, peso: .bold)
            apertar(nome)
            paineis.append(painel(linha([nome, ordem]), [Tabuleiro(sugestao.ninjas, sugestao.casas, imagens, altura: 0.76)]))
        } else {
            paineis.append(painel("Formação", [ordem, Tabuleiro(sugestao.ninjas, sugestao.casas, imagens)]))
        }
        var meios: [UIView] = []
        // Quando não há, a folha diz por quê.
        if sugestao.tatica != nil || !sugestao.sobreATatica.isEmpty {
            let nome: [UIView] = sugestao.tatica.map { [letra($0, 13, peso: .bold, cor: Cor.viva)] } ?? []
            meios.append(painel("Tática", nome + [letra(sugestao.sobreATatica, 10.5, cor: Cor.apagada)]))
        }
        if sugestao.ajuda != nil || !sugestao.sobreAAjuda.isEmpty {
            meios.append(painel("Ajuda ninja", ajuda(sugestao.ajuda, sugestao.sobreAAjuda)))
        }
        if !meios.isEmpty {
            let par = UIStackView(arrangedSubviews: meios)
            par.spacing = 8
            par.distribution = .fillEqually
            paineis.append(par)
        }
        if let evoluir = sugestao.ajudaEvoluir {
            // A mesma de cima não repete o desenho.
            let nova = evoluir.nome == sugestao.ajuda?.nome ? nil : evoluir
            paineis.append(gaveta("Ajuda ninja que vale evoluir", ajuda(nova, sugestao.sobreEvoluir)))
        }
        if !sugestao.esotericas.isEmpty {
            let linhas = sugestao.esotericas.enumerated().map { i, vez -> UIView in
                let numero = letra("\(i + 1)", 15, peso: .heavy, cor: Cor.viva)
                apertar(numero)
                let rodadas = (vez.rodadas.count > 1 ? "Rodadas " : "Rodada ") + vez.rodadas.map(String.init).joined(separator: ", ")
                let nomes = coluna([letra(vez.nome, 11.5, peso: .bold), letra(vez.esoterica, 10.5, cor: Cor.apagada), letra(rodadas, 10.5, cor: Cor.viva)], 0)
                return linha([numero, figura(vez.retrato, 28, redonda: true), nomes])
            }
            let guardar: [UIView] = sugestao.sobreAsEsotericas.isEmpty ? [] : [letra(sugestao.sobreAsEsotericas, 10.5, cor: Cor.apagada)]
            paineis.append(painel("Qual esotérica soltar primeiro", linhas + guardar))
        }
        return paineis
    }

    private func ladoDireito(_ sugestao: CompViewController.Sugestao) -> [UIView] {
        var paineis: [UIView] = []
        if let placar = sugestao.placar {
            let times = rivais(placar)
            paineis.append(painel("Contra o ranking", confrontos(placar) + (naTela ? [] : times)))
            if naTela, !times.isEmpty { paineis.append(gaveta("De quem ganha e para quem perde", times)) }
        }
        if let lutas = sugestao.historico { paineis.append(painel("Suas lutas", historico(lutas))) }
        if !sugestao.talentos.isEmpty {
            let talentos = UIStackView(arrangedSubviews: sugestao.talentos.map(talento))
            talentos.distribution = .fillEqually
            talentos.alignment = .top
            talentos.spacing = 6
            paineis.append(painel("Talentos do seu personagem", [talentos]))
            paineis.append(painel("Invocação", ajuda(sugestao.invocacao, sugestao.sobreAInvocacao)))
        }
        if !sugestao.corrente.isEmpty { paineis.append(gaveta("Maior corrente (combo)", [corrente(sugestao)])) }
        paineis.append(gaveta("Números do time", numeros(sugestao)))
        return paineis
    }

    private func ajuda(_ item: CompViewController.Item?, _ sobre: String) -> [UIView] {
        let quem: [UIView] = item.map { [linha([figura($0.icone, 34, redonda: true), letra($0.nome, 11.5, peso: .bold)])] } ?? []
        return quem + [letra(sobre, 10.5, cor: Cor.apagada)]
    }

    private func talento(_ item: CompViewController.Item) -> UIView {
        let nome = letra(item.nome, 9.5, peso: .semibold)
        nome.textAlignment = .center
        let tudo = coluna([figura(item.icone, 42, redonda: true), nome], 4)
        tudo.alignment = .center
        return tudo
    }

    private func corrente(_ sugestao: CompViewController.Sugestao) -> UIView {
        var bolas: [UIView] = []
        let linhas = sugestao.corrente.enumerated().map { i, elo -> UIView in
            let bola = numero(i + 1)
            bolas.append(bola)
            let retrato = sugestao.ninjas.first { $0.nome == elo.quem }?.retrato ?? ""
            let nomes = coluna([letra(elo.quem, 11, peso: .bold), letra(elo.habilidade.nome, 10, cor: Cor.apagada)], 0)
            let depois = selo(elo.depois, Tinta.doEstado(elo.depois), 8.5)
            return linha([bola, figura(retrato, 27, redonda: true), figura(elo.habilidade.icone, 27, redonda: false), nomes, depois])
        }
        let tudo = coluna(linhas, 5)
        // O fio que liga os números passa por trás deles.
        if let primeira = bolas.first, let ultima = bolas.last, bolas.count > 1 {
            let fio = UIView()
            fio.backgroundColor = Cor.vermelho
            fio.translatesAutoresizingMaskIntoConstraints = false
            tudo.insertSubview(fio, at: 0)
            NSLayoutConstraint.activate([
                fio.widthAnchor.constraint(equalToConstant: 2),
                fio.centerXAnchor.constraint(equalTo: primeira.centerXAnchor),
                fio.topAnchor.constraint(equalTo: primeira.centerYAnchor),
                fio.bottomAnchor.constraint(equalTo: ultima.centerYAnchor),
            ])
        }
        return tudo
    }

    private func numeros(_ sugestao: CompViewController.Sugestao) -> [UIView] {
        let nomes = ["Esotérica", "Perseguição", "Ataque básico"]
        let cores = [Tinta.roxo, Cor.vermelho, Tinta.azul]
        let partes = zip(zip(nomes, cores), sugestao.dano).map { ($0.0, $0.1, $1) }
        let legendas = partes.map { nome, cor, quanto -> UIView in
            let ponto = UIView()
            ponto.backgroundColor = cor
            ponto.layer.cornerRadius = 4
            medir(ponto, 8, 8)
            return linha([ponto, letra("\(quanto)% \(nome)", 10.5, peso: .semibold)], 5)
        }
        let legenda = UIStackView(arrangedSubviews: legendas + [UIView()])
        legenda.spacing = 12
        let media = String(format: "%.1f", sugestao.perseguicoesPorRodada).replacingOccurrences(of: ".", with: ",")
        let valor = letra(media, 24, peso: .black, cor: Cor.viva)
        apertar(valor)
        var tudo: [UIView] = [
            letra("De onde vem o dano", 10, cor: Cor.apagada),
            barra(partes.map { ($0.1, $0.2) }),
            legenda,
            linha([valor, letra("perseguições por rodada, em média", 11)]),
        ]
        if !sugestao.usados.isEmpty {
            tudo.append(letra("Uso em \(sugestao.timesDoRanking) times do ranking", 10, cor: Cor.apagada))
            let usados = UIStackView(arrangedSubviews: sugestao.usados.map { usado in
                let retrato = sugestao.ninjas.first { $0.nome == usado.nome }?.retrato
                let nome = letra(separar(usado.nome).0, 10, peso: .semibold)
                let textos = coluna([nome, letra("\(usado.times)", 13, peso: .black, cor: Cor.viva)], 0)
                return linha((retrato.map { [figura($0, 27, redonda: true)] } ?? []) + [textos], 5)
            })
            usados.distribution = .fillEqually
            usados.spacing = 8
            tudo.append(usados)
        }
        tudo.append(letra("\(sugestao.observacao) Estimativa pelas fichas do jogo.", 9.5, cor: Cor.apagada))
        return tudo
    }

    /// O dano dividido, cada parte com a largura da sua porcentagem.
    private func barra(_ partes: [(UIColor, Int)]) -> UIView {
        let visiveis = partes.filter { $0.1 > 0 }
        let pedacos = visiveis.map { cor, _ -> UIView in
            let pedaco = UIView()
            pedaco.backgroundColor = cor
            return pedaco
        }
        let tudo = UIStackView(arrangedSubviews: pedacos)
        tudo.spacing = 2
        tudo.layer.cornerRadius = 6
        tudo.clipsToBounds = true
        tudo.heightAnchor.constraint(equalToConstant: 14).isActive = true
        if let primeiro = pedacos.first {
            for (pedaco, parte) in zip(pedacos, visiveis).dropFirst() {
                let proporcao = CGFloat(parte.1) / CGFloat(visiveis[0].1)
                pedaco.widthAnchor.constraint(equalTo: primeiro.widthAnchor, multiplier: proporcao).isActive = true
            }
        }
        return tudo
    }

    // MARK: Peças

    /// Na tela começa fechado e abre com um toque no título.
    private func gaveta(_ titulo: String, _ partes: [UIView]) -> UIView {
        guard naTela else { return painel(titulo, partes) }
        let dentro = coluna(partes, 6)
        dentro.isHidden = true
        let seta = { (aberta: Bool) in
            UIImage(systemName: aberta ? "chevron.up" : "chevron.down", withConfiguration: UIImage.SymbolConfiguration(pointSize: 11, weight: .bold))
        }
        var forma = UIButton.Configuration.plain()
        forma.attributedTitle = PainelViewController.negrito(titulo, 14)
        forma.image = seta(false)
        forma.imagePlacement = .trailing
        forma.imagePadding = 8
        forma.contentInsets = .init(top: 6, leading: 0, bottom: 6, trailing: 0)
        forma.baseForegroundColor = .white
        let topo = UIButton(configuration: forma)
        topo.contentHorizontalAlignment = .leading
        topo.accessibilityValue = "Fechado"
        topo.addAction(UIAction { [weak topo, weak dentro] _ in
            guard let topo, let dentro else { return }
            dentro.isHidden.toggle()
            topo.configuration?.image = seta(!dentro.isHidden)
            topo.accessibilityValue = dentro.isHidden ? "Fechado" : "Aberto"
        }, for: .touchUpInside)
        return painel(topo, [dentro])
    }

    private func painel(_ titulo: String, _ partes: [UIView]) -> UIView {
        painel(letra(titulo, 14, peso: .bold), partes)
    }

    private func painel(_ topo: UIView, _ partes: [UIView]) -> UIView {
        // O que sobra de altura fica embaixo, sem esticar os textos.
        let sobra = UIView()
        sobra.setContentHuggingPriority(.init(1), for: .vertical)
        let dentro = coluna([topo] + partes + [sobra], 6)
        dentro.setCustomSpacing(0, after: partes.last ?? topo)
        dentro.isLayoutMarginsRelativeArrangement = true
        dentro.directionalLayoutMargins = NSDirectionalEdgeInsets(top: 10, leading: 12, bottom: 11, trailing: 12)
        dentro.backgroundColor = Cor.cartao
        dentro.layer.cornerRadius = 14
        dentro.layer.borderWidth = 1
        dentro.layer.borderColor = Cor.borda.cgColor
        return dentro
    }

    private func coluna(_ partes: [UIView], _ espaco: CGFloat) -> UIStackView {
        let pilha = UIStackView(arrangedSubviews: partes)
        pilha.axis = .vertical
        pilha.spacing = espaco
        return pilha
    }

    private func linha(_ partes: [UIView], _ espaco: CGFloat = 8) -> UIStackView {
        let pilha = UIStackView(arrangedSubviews: partes)
        pilha.spacing = espaco
        pilha.alignment = .center
        return pilha
    }

    private func letra(_ texto: String, _ tamanho: CGFloat, peso: UIFont.Weight = .regular, cor: UIColor = .white) -> UILabel {
        let rotulo = UILabel()
        rotulo.text = texto
        rotulo.font = .systemFont(ofSize: tamanho, weight: peso)
        rotulo.textColor = cor
        rotulo.numberOfLines = 0
        return rotulo
    }

    /// Não deixa a peça esticar nem encolher na linha.
    private func apertar(_ parte: UIView) {
        parte.setContentHuggingPriority(.required, for: .horizontal)
        parte.setContentCompressionResistancePriority(.required, for: .horizontal)
    }

    private func medir(_ parte: UIView, _ largura: CGFloat, _ altura: CGFloat) {
        parte.widthAnchor.constraint(equalToConstant: largura).isActive = true
        parte.heightAnchor.constraint(equalToConstant: altura).isActive = true
    }

    private func figura(_ nome: String, _ lado: CGFloat, redonda: Bool) -> UIView {
        let imagem = UIImageView(image: imagens[nome])
        imagem.contentMode = .scaleAspectFill
        imagem.backgroundColor = Cor.campo
        imagem.layer.cornerRadius = redonda ? lado / 2 : 5
        imagem.layer.borderWidth = 1.2
        imagem.layer.borderColor = Cor.borda.cgColor
        imagem.clipsToBounds = true
        medir(imagem, lado, lado)
        return imagem
    }

    private func numero(_ valor: Int, _ depois: String = "") -> UIView {
        let bola = letra("\(valor)\(depois)", 10.5, peso: .heavy)
        bola.textAlignment = .center
        bola.backgroundColor = Cor.vinho
        bola.layer.cornerRadius = 9.5
        bola.layer.borderWidth = 1
        bola.layer.borderColor = Cor.vermelho.cgColor
        bola.clipsToBounds = true
        medir(bola, 19, 19)
        return bola
    }

    private func selo(_ texto: String, _ cor: UIColor, _ tamanho: CGFloat) -> UIView {
        let rotulo = letra(texto, tamanho, peso: .heavy)
        rotulo.numberOfLines = 1
        apertar(rotulo)
        let caixa = UIStackView(arrangedSubviews: [rotulo])
        caixa.isLayoutMarginsRelativeArrangement = true
        caixa.directionalLayoutMargins = NSDirectionalEdgeInsets(top: 3, leading: 8, bottom: 3, trailing: 8)
        caixa.backgroundColor = cor.withAlphaComponent(0.32)
        caixa.layer.cornerRadius = 7
        caixa.layer.borderWidth = 1
        caixa.layer.borderColor = cor.cgColor
        return caixa
    }
}

// MARK: - Entrada

/// Uma conta que o jogador mandou salvar.
private struct ContaSalva: Codable {
    let servidor: Int
    let usuario: String
    var senha: String
    /// Vazio é sem grupo.
    var grupo = ""

    func mesma(_ servidor: Int, _ usuario: String) -> Bool { self.servidor == servidor && self.usuario == usuario }
}

/// As contas guardadas nas Chaves do iOS, cifradas e só neste iPhone.
private enum ContasSalvas {
    private static func chave(_ servico: String) -> [CFString: Any] {
        [kSecClass: kSecClassGenericPassword, kSecAttrService: servico]
    }
    private static let lista = chave("eclipse-ninja-contas")
    /// Até a build 25 só uma senha era guardada, e o usuário dela ficava nas preferências.
    private static let antiga = chave("eclipse-ninja")

    private static func dados(_ chave: [CFString: Any]) -> (OSStatus, Data?) {
        var dados: CFTypeRef?
        let pedido = chave.merging([kSecReturnData: true]) { $1 }
        let estado = SecItemCopyMatching(pedido as CFDictionary, &dados)
        return (estado, dados as? Data)
    }

    /// Nada se o iOS não deixou ler: gravar por cima perderia as contas.
    static func ler() -> [ContaSalva]? {
        let (estado, guardadas) = dados(lista)
        if estado == errSecSuccess { return guardadas.flatMap { try? JSONDecoder().decode([ContaSalva].self, from: $0) } }
        guard estado == errSecItemNotFound else { return nil }
        guard let senha = dados(antiga).1.flatMap({ String(data: $0, encoding: .utf8) }),
              let usuario = UserDefaults.standard.string(forKey: "usuario") else { return [] }
        return [ContaSalva(servidor: UserDefaults.standard.integer(forKey: "servidor"), usuario: usuario, senha: senha)]
    }

    static func mudar(_ fazer: (inout [ContaSalva]) -> Void) {
        guard var contas = ler() else { return }
        fazer(&contas)
        guard let dados = try? JSONEncoder().encode(contas) else { return }
        var estado = SecItemUpdate(lista as CFDictionary, [kSecValueData: dados] as CFDictionary)
        if estado == errSecItemNotFound {
            let nova = lista.merging([
                kSecValueData: dados,
                kSecAttrAccessible: kSecAttrAccessibleWhenUnlockedThisDeviceOnly,
            ]) { $1 }
            estado = SecItemAdd(nova as CFDictionary, nil)
        }
        if estado == errSecSuccess { SecItemDelete(antiga as CFDictionary) }
    }
}

/// Cores do launcher do jogo.
private enum Cor {
    static let vinho = UIColor(red: 0.52, green: 0.13, blue: 0.21, alpha: 1)
    static let vermelho = UIColor(red: 0.90, green: 0.22, blue: 0.34, alpha: 1)
    static let borda = UIColor(red: 0.60, green: 0.32, blue: 0.38, alpha: 0.6)
    static let campo = UIColor(red: 0.20, green: 0.12, blue: 0.16, alpha: 0.85)
    static let cartao = UIColor(red: 0.05, green: 0.02, blue: 0.04, alpha: 0.78)
    static let apagada = UIColor(white: 0.78, alpha: 1)
    /// O vermelho das letras, mais claro que o das bordas.
    static let viva = UIColor(red: 1, green: 0.36, blue: 0.47, alpha: 1)
}

final class EntradaViewController: UIViewController, UITextFieldDelegate {
    private let servidor = UISegmentedControl(items: ["S1 — Origem", "S2 — Penumbra"])
    private let usuario = UITextField()
    private let senha = UITextField()
    private let salvar = UIButton(configuration: .plain())
    private let contas = UIButton(configuration: .plain())
    private let entrar = UIButton(configuration: .filled())
    private let baixar = UIButton(configuration: .plain())
    private let reparar = UIButton(configuration: .plain())
    private let aviso = UILabel()
    private let progresso = UILabel()
    private var relogio: Timer?
    private var entrando = false
    private var baixando = false
    /// Se o jogador pediu o download ou o reparo nesta tela: o que baixa sozinho durante o jogo não vira recado aqui.
    private var pediu = false
    /// A conta da última entrada, só na memória: o Relogin funciona mesmo sem a senha salva.
    private var conta: (servidor: UInt32, usuario: String, senha: String)?
    private let pasta: URL
    private var arquivoDaMedicao: URL { pasta.appendingPathComponent("medicao.json") }

    init(pasta: URL) {
        self.pasta = pasta
        super.init(nibName: nil, bundle: nil)
    }

    required init?(coder: NSCoder) { fatalError("sem storyboard") }

    override var prefersStatusBarHidden: Bool { true }
    override var supportedInterfaceOrientations: UIInterfaceOrientationMask { .landscape }

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = .black
        overrideUserInterfaceStyle = .dark

        let fundo = UIImageView(image: Bundle.main.path(forResource: "fundo", ofType: "jpg").flatMap(UIImage.init(contentsOfFile:)))
        fundo.contentMode = .scaleAspectFill
        fundo.frame = view.bounds
        fundo.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        view.addSubview(fundo)

        let titulo = UILabel()
        titulo.text = "Eclipse Ninja"
        titulo.font = UIFont(name: "Georgia", size: 28) ?? .systemFont(ofSize: 28)
        titulo.textColor = .white
        titulo.textAlignment = .center

        servidor.selectedSegmentIndex = UserDefaults.standard.integer(forKey: "servidor")
        servidor.selectedSegmentTintColor = Cor.vinho
        servidor.setTitleTextAttributes([.foregroundColor: UIColor.white], for: .normal)
        usuario.text = UserDefaults.standard.string(forKey: "usuario")
        senha.text = ContasSalvas.ler()?.first { $0.mesma(servidor.selectedSegmentIndex, usuario.text ?? "") }?.senha
        senha.isSecureTextEntry = true
        senha.returnKeyType = .go

        salvar.configurationUpdateHandler = { botao in
            var aparencia = UIButton.Configuration.plain()
            aparencia.image = UIImage(systemName: botao.isSelected ? "checkmark.square.fill" : "square")
            aparencia.imagePadding = 6
            aparencia.contentInsets = .init(top: 6, leading: 0, bottom: 6, trailing: 6)
            aparencia.attributedTitle = Self.letras("Salvar login e senha", 13)
            aparencia.titleLineBreakMode = .byTruncatingTail
            aparencia.baseForegroundColor = .white
            aparencia.background.backgroundColor = .clear
            botao.configuration = aparencia
        }
        salvar.isSelected = UserDefaults.standard.object(forKey: "salvarSenha") as? Bool ?? true
        salvar.addAction(UIAction { [weak self] _ in
            guard let self else { return }
            salvar.isSelected.toggle()
            UserDefaults.standard.set(salvar.isSelected, forKey: "salvarSenha")
            if !salvar.isSelected { esquecerEsta() }
        }, for: .touchUpInside)
        let esquecer = atalho("Esquecer", Cor.vermelho) { tela in
            tela.esquecerEsta()
            UserDefaults.standard.removeObject(forKey: "usuario")
            tela.usuario.text = ""
            tela.senha.text = ""
            tela.conta = nil
        }
        salvar.setContentCompressionResistancePriority(.required, for: .horizontal)
        contas.showsMenuAsPrimaryAction = true
        arrumarContas()
        let guardar = UIStackView(arrangedSubviews: [salvar, UIView(), contas, esquecer])
        guardar.spacing = 16

        entrar.configuration?.attributedTitle = Self.letras("Entrar", 16, .semibold)
        entrar.configuration?.baseBackgroundColor = Cor.vinho
        entrar.configuration?.baseForegroundColor = .white
        entrar.configuration?.background.cornerRadius = 4
        entrar.addTarget(self, action: #selector(tocouEntrar), for: .touchUpInside)
        entrar.heightAnchor.constraint(equalToConstant: 40).isActive = true

        darTitulo(baixar, "Baixar arquivos")
        baixar.addTarget(self, action: #selector(tocouBaixar), for: .touchUpInside)
        darTitulo(reparar, "Reparar cliente")
        reparar.addTarget(self, action: #selector(tocouReparar), for: .touchUpInside)
        let relatorio = atalho("Baixar relatório", .white) { enviarRelatorio(de: $0) }
        let atalhos = UIStackView(arrangedSubviews: [baixar, reparar, relatorio])
        atalhos.distribution = .equalSpacing

        aviso.textColor = .systemOrange
        progresso.textColor = Cor.apagada
        for rotulo in [aviso, progresso] {
            rotulo.numberOfLines = 0
            rotulo.font = .systemFont(ofSize: 12)
        }

        let pilha = UIStackView(arrangedSubviews: [
            titulo, servidor, campo(usuario, "Usuário", .username), campo(senha, "Senha", .password),
            guardar, aviso, entrar, atalhos, progresso,
        ])
        pilha.axis = .vertical
        pilha.spacing = 6
        pilha.isLayoutMarginsRelativeArrangement = true
        pilha.directionalLayoutMargins = .init(top: 8, leading: 24, bottom: 12, trailing: 24)
        pilha.backgroundColor = Cor.cartao
        pilha.layer.cornerRadius = 18
        pilha.layer.borderWidth = 1
        pilha.layer.borderColor = Cor.borda.cgColor
        pilha.translatesAutoresizingMaskIntoConstraints = false
        let rolagem = UIScrollView()
        rolagem.contentInsetAdjustmentBehavior = .never
        rolagem.keyboardDismissMode = .interactive
        rolagem.translatesAutoresizingMaskIntoConstraints = false
        // O cartão fica no meio enquanto couber; com o teclado aberto, a tela rola.
        let area = UIView()
        area.translatesAutoresizingMaskIntoConstraints = false
        area.addSubview(pilha)
        rolagem.addSubview(area)
        view.addSubview(rolagem)
        let naTela = area.heightAnchor.constraint(equalTo: rolagem.frameLayoutGuide.heightAnchor)
        naTela.priority = .defaultLow
        NSLayoutConstraint.activate([
            rolagem.topAnchor.constraint(equalTo: view.topAnchor),
            rolagem.bottomAnchor.constraint(equalTo: view.keyboardLayoutGuide.topAnchor),
            rolagem.leadingAnchor.constraint(equalTo: view.leadingAnchor),
            rolagem.trailingAnchor.constraint(equalTo: view.trailingAnchor),
            area.topAnchor.constraint(equalTo: rolagem.contentLayoutGuide.topAnchor),
            area.bottomAnchor.constraint(equalTo: rolagem.contentLayoutGuide.bottomAnchor),
            area.leadingAnchor.constraint(equalTo: rolagem.contentLayoutGuide.leadingAnchor),
            area.trailingAnchor.constraint(equalTo: rolagem.contentLayoutGuide.trailingAnchor),
            area.widthAnchor.constraint(equalTo: rolagem.frameLayoutGuide.widthAnchor),
            area.heightAnchor.constraint(greaterThanOrEqualTo: rolagem.frameLayoutGuide.heightAnchor),
            naTela,
            pilha.topAnchor.constraint(greaterThanOrEqualTo: area.topAnchor, constant: 8),
            pilha.centerXAnchor.constraint(equalTo: area.centerXAnchor, constant: 75),
            pilha.centerYAnchor.constraint(equalTo: area.centerYAnchor),
            pilha.widthAnchor.constraint(equalToConstant: 480),
        ])
        relogio = Timer.scheduledTimer(withTimeInterval: 0.3, repeats: true) { [weak self] _ in self?.atualizar() }

        // Só para a prova automática no simulador: abre o jogo sem conta.
        if ProcessInfo.processInfo.environment["EN_PROVA"] != nil {
            comecar(servidor: 99, usuario: "", senha: "")
            #if targetEnvironment(simulator)
            en_provar_video(pasta.path)
            CompViewController.provar(pasta)
            #endif
        }
    }

    private static func letras(_ texto: String, _ tamanho: CGFloat, _ peso: UIFont.Weight = .regular) -> AttributedString {
        AttributedString(texto, attributes: AttributeContainer([.font: UIFont.systemFont(ofSize: tamanho, weight: peso)]))
    }

    private func darTitulo(_ botao: UIButton, _ nome: String, _ cor: UIColor = .white) {
        botao.configuration?.attributedTitle = Self.letras(nome, 13, .medium)
        botao.configuration?.baseForegroundColor = cor
        botao.configuration?.contentInsets = .init(top: 6, leading: 0, bottom: 6, trailing: 0)
    }

    private func atalho(_ nome: String, _ cor: UIColor, _ fazer: @escaping (EntradaViewController) -> Void) -> UIButton {
        let botao = UIButton(configuration: .plain())
        darTitulo(botao, nome, cor)
        botao.addAction(UIAction { [weak self] _ in if let self { fazer(self) } }, for: .touchUpInside)
        return botao
    }

    private func campo(_ campo: UITextField, _ nome: String, _ tipo: UITextContentType) -> UIView {
        campo.accessibilityLabel = nome
        campo.textContentType = tipo
        campo.autocorrectionType = .no
        campo.autocapitalizationType = .none
        campo.textColor = .white
        campo.tintColor = Cor.vermelho
        campo.backgroundColor = Cor.campo
        campo.layer.borderWidth = 1
        campo.layer.borderColor = Cor.borda.cgColor
        campo.leftView = UIView(frame: CGRect(x: 0, y: 0, width: 8, height: 1))
        campo.leftViewMode = .always
        campo.clearButtonMode = .whileEditing
        campo.delegate = self
        campo.heightAnchor.constraint(equalToConstant: 38).isActive = true
        let rotulo = UILabel()
        rotulo.text = nome
        rotulo.font = .systemFont(ofSize: 13)
        rotulo.textColor = Cor.apagada
        let grupo = UIStackView(arrangedSubviews: [rotulo, campo])
        grupo.axis = .vertical
        grupo.spacing = 3
        return grupo
    }

    func textFieldShouldReturn(_ campo: UITextField) -> Bool {
        if campo === usuario { senha.becomeFirstResponder() } else { tocouEntrar() }
        return true
    }

    // MARK: Contas salvas

    private var nomeDigitado: String { usuario.text?.trimmingCharacters(in: .whitespaces) ?? "" }

    /// Só a conta que está nos campos: as outras continuam salvas.
    private func esquecerEsta() {
        let (onde, nome) = (servidor.selectedSegmentIndex, nomeDigitado)
        ContasSalvas.mudar { $0.removeAll { $0.mesma(onde, nome) } }
        arrumarContas()
    }

    /// Refaz o menu das contas, com uma parte para cada grupo.
    private func arrumarContas() {
        let salvas = ContasSalvas.ler() ?? []
        contas.isHidden = salvas.isEmpty
        darTitulo(contas, "Contas (\(salvas.count))")
        let grupos = Set(salvas.map(\.grupo)).sorted()
        let partes = grupos.map { grupo -> UIMenu in
            let botoes = salvas.filter { $0.grupo == grupo }.map { salva -> UIAction in
                UIAction(title: salva.usuario, subtitle: "S\(salva.servidor + 1)") { [weak self] _ in self?.escolher(salva) }
            }
            return UIMenu(title: grupo.isEmpty ? "Sem grupo" : grupo, options: .displayInline, children: botoes)
        }
        let mover = (grupos + (grupos.contains("") ? [] : [""])).map { grupo in
            UIAction(title: grupo.isEmpty ? "Sem grupo" : grupo) { [weak self] _ in self?.mover(para: grupo) }
        }
        let novo = UIAction(title: "Novo grupo…", image: UIImage(systemName: "plus")) { [weak self] _ in self?.pedirGrupo() }
        let organizar = UIMenu(title: "Mover a conta escolhida para…", image: UIImage(systemName: "folder"), children: mover + [novo])
        contas.menu = UIMenu(children: partes + [organizar])
    }

    /// Só preenche: entrar derruba quem estiver nela em outro aparelho.
    private func escolher(_ salva: ContaSalva) {
        guard !entrando else { return }
        servidor.selectedSegmentIndex = salva.servidor
        usuario.text = salva.usuario
        senha.text = salva.senha
        salvar.isSelected = true
        UserDefaults.standard.set(true, forKey: "salvarSenha")
        aviso.text = nil
    }

    private func mover(para grupo: String) {
        let (onde, nome) = (servidor.selectedSegmentIndex, nomeDigitado)
        var achou = false
        ContasSalvas.mudar { contas in
            guard let i = contas.firstIndex(where: { $0.mesma(onde, nome) }) else { return }
            contas[i].grupo = grupo
            achou = true
        }
        aviso.text = achou ? nil : "Escolha primeiro uma conta salva."
        arrumarContas()
    }

    private func pedirGrupo() {
        let pergunta = UIAlertController(title: "Novo grupo", message: "Para a conta \(nomeDigitado).", preferredStyle: .alert)
        pergunta.addTextField { $0.placeholder = "Nome do grupo" }
        pergunta.addAction(UIAlertAction(title: "Cancelar", style: .cancel))
        pergunta.addAction(UIAlertAction(title: "Criar", style: .default) { [weak self, weak pergunta] _ in
            let nome = pergunta?.textFields?.first?.text?.trimmingCharacters(in: .whitespaces) ?? ""
            if !nome.isEmpty { self?.mover(para: nome) }
        })
        present(pergunta, animated: true)
    }

    @objc private func tocouEntrar() {
        let nome = nomeDigitado
        guard !nome.isEmpty, let segredo = senha.text, !segredo.isEmpty else {
            aviso.text = "Informe o usuário e a senha."
            return
        }
        UserDefaults.standard.set(nome, forKey: "usuario")
        UserDefaults.standard.set(servidor.selectedSegmentIndex, forKey: "servidor")
        if !salvar.isSelected {
            esquecerEsta()
            senha.text = ""
        }
        comecar(servidor: UInt32(servidor.selectedSegmentIndex), usuario: nome, senha: segredo)
    }

    /// Só depois de o servidor aceitar: um erro de digitação não vira conta nem apaga a senha certa.
    private func guardarConta() {
        guard salvar.isSelected, let conta, !conta.usuario.isEmpty else { return }
        let onde = Int(conta.servidor)
        ContasSalvas.mudar { contas in
            if let i = contas.firstIndex(where: { $0.mesma(onde, conta.usuario) }) {
                contas[i].senha = conta.senha
            } else {
                contas.append(ContaSalva(servidor: onde, usuario: conta.usuario, senha: conta.senha))
            }
        }
        arrumarContas()
    }

    private func comecar(servidor: UInt32, usuario: String, senha: String) {
        guard !entrando else { return }
        entrando = true
        pediu = false
        conta = (servidor, usuario, senha)
        entrar.isEnabled = false
        view.endEditing(true)
        // O jogo fica com a internet só para ele.
        en_parar_de_baixar()
        en_entrar(servidor, usuario, senha)
    }

    private func pedirArquivos(tudo: Bool) {
        pediu = true
        en_baixar(tudo)
    }

    @objc private func tocouBaixar() {
        if en_numeros().antecipando {
            en_parar_de_baixar()
            return
        }
        let escolha = UIAlertController(
            title: "Baixar arquivos antes",
            message: "Deixe o app aberto e o iPhone no Wi-Fi. Se parar, ele continua de onde estava. No Wi-Fi, o principal também é baixado aos poucos enquanto você joga.",
            preferredStyle: .alert)
        escolha.addAction(UIAlertAction(title: "Principal (sem lutas e histórias)", style: .default) { [weak self] _ in self?.pedirArquivos(tudo: false) })
        escolha.addAction(UIAlertAction(title: "Tudo (cerca de 9 GB)", style: .default) { [weak self] _ in self?.pedirArquivos(tudo: true) })
        escolha.addAction(UIAlertAction(title: "Cancelar", style: .cancel))
        present(escolha, animated: true)
    }

    private static func reparo(_ n: Numeros, _ andamento: String) -> String {
        let feitos = n.reparados == 1 ? "1 arquivo reparado" : "\(n.reparados) arquivos reparados"
        if n.antecipando {
            return n.antecipado_total == 0 ? "Preparando o reparo…" : "Conferindo: \(andamento), \(feitos)"
        }
        if n.antecipado_falhas > 0 {
            return "O reparo não terminou (\(feitos)): o site do jogo não respondeu. Tente de novo em alguns minutos."
        }
        if n.antecipado_total == 0 || n.antecipado < n.antecipado_total { return "Reparo parado em \(andamento), \(feitos)" }
        return n.reparados == 0 ? "✓ Todos os arquivos estão certos." : "✓ Reparo concluído: \(feitos)."
    }

    @objc private func tocouReparar() {
        guard !entrando else { return }
        let pergunta = UIAlertController(
            title: "Reparar cliente",
            message: "Conferir arquivos essenciais e opcionais instalados? Apenas os que precisarem de reparo serão baixados.",
            preferredStyle: .alert)
        pergunta.addAction(UIAlertAction(title: "Não", style: .cancel))
        let sim = UIAlertAction(title: "Sim", style: .default) { [weak self] _ in
            guard let self, !entrando else { return }
            pediu = true
            en_reparar()
        }
        pergunta.addAction(sim)
        pergunta.preferredAction = sim
        present(pergunta, animated: true)
    }

    private func atualizar() {
        let n = en_numeros()
        if n.antecipando != baixando {
            baixando = n.antecipando
            if presentedViewController as? JogoViewController == nil { UIApplication.shared.isIdleTimerDisabled = baixando }
            darTitulo(baixar, !baixando ? "Baixar arquivos" : n.reparando ? "Parar reparo" : "Parar de baixar")
            reparar.isEnabled = !baixando
        }
        let andamento = "\(mb(n.antecipado)) de \(mb(n.antecipado_total)) MB"
        if !n.antecipando, !pediu {
            progresso.text = nil
        } else if n.reparando {
            progresso.text = Self.reparo(n, andamento)
        } else if n.antecipando {
            progresso.text = n.antecipado_total == 0 ? "Conferindo os arquivos…" : "Baixando: \(andamento)"
        } else if n.antecipado_total > 0, n.antecipado >= n.antecipado_total {
            progresso.text = n.antecipando_tudo
                ? "✓ Jogo completo e atualizado. Não precisa baixar nada."
                : "✓ Jogo principal atualizado. Lutas e histórias baixam quando você joga."
        } else if n.antecipado_falhas > 0 {
            progresso.text = "O site do jogo não respondeu. Espere alguns minutos e tente de novo."
        } else if n.antecipado_total > 0 {
            progresso.text = "Download parado em \(andamento)"
        }

        guard entrando, let dados = texto(en_estado())?.data(using: .utf8),
              let estado = try? JSONDecoder().decode([String: String].self, from: dados) else { return }
        switch estado["fase"] {
        case "ocupado":
            aviso.text = estado["texto"]
        case "falhou":
            aviso.text = estado["texto"]
            entrando = false
            entrar.isEnabled = true
        case "pronto":
            guard presentedViewController == nil else { return }
            entrando = false
            aviso.text = nil
            guardarConta()
            let jogo = JogoViewController(medicao: arquivoDaMedicao) { [weak self] motivo, relogar in
                guard let self else { return }
                aviso.text = motivo
                entrar.isEnabled = true
                if relogar, let conta { comecar(servidor: conta.servidor, usuario: conta.usuario, senha: conta.senha) }
            }
            jogo.modalPresentationStyle = .fullScreen
            present(jogo, animated: false)
        default:
            break
        }
    }
}

// MARK: - App

@main
final class AppDelegate: UIResponder, UIApplicationDelegate, UNUserNotificationCenterDelegate {
    var window: UIWindow?

    func applicationDidBecomeActive(_ application: UIApplication) { Agenda.unica.renovarAvisos() }

    /// Sem isto o iOS não mostra o aviso da agenda com o app aberto, que é quando ele está jogando.
    func userNotificationCenter(_ center: UNUserNotificationCenter, willPresent notification: UNNotification,
                                withCompletionHandler completionHandler: @escaping (UNNotificationPresentationOptions) -> Void) {
        completionHandler([.banner, .list, .sound])
    }

    func application(_ application: UIApplication, didFinishLaunchingWithOptions _: [UIApplication.LaunchOptionsKey: Any]?) -> Bool {
        // Application Support: o iOS não apaga estes arquivos para liberar espaço, ao contrário do cache do navegador.
        var pasta = pastaDoJogo
        try? FileManager.default.createDirectory(at: pasta, withIntermediateDirectories: true)
        var fora = URLResourceValues()
        fora.isExcludedFromBackup = true // são gigabytes que podem ser baixados de novo
        try? pasta.setResourceValues(fora)
        aberturaDoApp = Date()
        let registro = pasta.appendingPathComponent("registro.txt")
        // O registro da última partida fica guardado: é nele que está o motivo de uma queda.
        // Se da vez passada ninguém jogou, o que vale continua sendo o que já estava guardado.
        let anterior = pasta.appendingPathComponent("registro-anterior.txt")
        let partida = Medicao.anterior(pasta.appendingPathComponent("medicao.json"))?.inicio ?? .distantPast
        let criado = try? registro.resourceValues(forKeys: [.creationDateKey]).creationDate
        if partida >= criado ?? .distantPast {
            try? FileManager.default.removeItem(at: anterior)
            try? FileManager.default.moveItem(at: registro, to: anterior)
        } else {
            try? FileManager.default.removeItem(at: registro)
        }
        UNUserNotificationCenter.current().delegate = self
        Agenda.unica.mostrarNomes()
        Rede.unica.iniciar()
        guard en_preparar(pasta.path, registro.path) else { fatalError("O motor não iniciou") }

        let janela = UIWindow(frame: UIScreen.main.bounds)
        janela.rootViewController = EntradaViewController(pasta: pasta)
        janela.makeKeyAndVisible()
        window = janela
        return true
    }
}
