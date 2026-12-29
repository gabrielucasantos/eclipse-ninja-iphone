import AVFoundation
import Metal
import Network
import os
import QuartzCore
import Security
import UIKit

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
        let quer = en_teclado()
        if quer != palco.isFirstResponder {
            if quer { palco.becomeFirstResponder() } else { palco.resignFirstResponder() }
        }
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
        let menu = UIAlertController(title: "Eclipse Ninja", message: nil, preferredStyle: .alert)
        menu.overrideUserInterfaceStyle = .dark
        menu.addAction(UIAlertAction(title: "Relogin", style: .default) { [weak self] _ in self?.sair(nil, relogar: true) })
        menu.addAction(UIAlertAction(title: "Logout", style: .destructive) { [weak self] _ in self?.sair(nil) })
        menu.addAction(UIAlertAction(title: "Voltar ao jogo", style: .cancel))
        present(menu, animated: true)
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
final class AppDelegate: UIResponder, UIApplicationDelegate {
    var window: UIWindow?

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
        Rede.unica.iniciar()
        guard en_preparar(pasta.path, registro.path) else { fatalError("O motor não iniciou") }

        let janela = UIWindow(frame: UIScreen.main.bounds)
        janela.rootViewController = EntradaViewController(pasta: pasta)
        janela.makeKeyAndVisible()
        window = janela
        return true
    }
}
