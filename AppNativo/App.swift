import AVFoundation
import os
import QuartzCore
import UIKit

/// Texto vindo do motor; nil quando ele devolve nulo.
private func texto(_ ponteiro: UnsafeMutablePointer<CChar>?) -> String? {
    guard let ponteiro else { return nil }
    defer { en_liberar(ponteiro) }
    return String(cString: ponteiro)
}

private func mb(_ bytes: UInt64) -> Int { Int(bytes / 1_048_576) }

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
        var terminouBem = false
    }

    private(set) var resumo = Resumo()
    private let arquivo: URL
    private var ultimo = CACurrentMediaTime()
    private var ativo = 0.0
    private var proxima = 0.0
    private var inicioDosNumeros = en_numeros()

    init(arquivo: URL) { self.arquivo = arquivo }

    static func anterior(_ arquivo: URL) -> Resumo? {
        (try? Data(contentsOf: arquivo)).flatMap { try? JSONDecoder().decode(Resumo.self, from: $0) }
    }

    /// Memória que o iOS cobra do app.
    private static func emUso() -> UInt64 {
        var info = task_vm_info_data_t()
        var tamanho = mach_msg_type_number_t(MemoryLayout<task_vm_info_data_t>.size / MemoryLayout<natural_t>.size)
        let certo = withUnsafeMutablePointer(to: &info) {
            $0.withMemoryRebound(to: integer_t.self, capacity: Int(tamanho)) {
                task_info(mach_task_self_, task_flavor_t(TASK_VM_INFO), $0, &tamanho)
            }
        }
        return certo == KERN_SUCCESS ? info.phys_footprint : 0
    }

    func quadro() {
        let agora = CACurrentMediaTime()
        let passou = agora - ultimo
        ultimo = agora
        ativo += passou
        // A pausa de abertura não conta como engasgo.
        if ativo > 5 { resumo.piorPausa = max(resumo.piorPausa, Int(passou * 1000)) }
        if ativo >= proxima {
            proxima = ativo + 10
            salvar()
        }
    }

    func voltou() { ultimo = CACurrentMediaTime() }

    func aviso() {
        resumo.avisosDoIOS += 1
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
        if let dados = try? JSONEncoder().encode(resumo) { try? dados.write(to: arquivo, options: .atomic) }
    }

    static func descrever(_ r: Resumo) -> String {
        """
        Tempo jogado: \(Int(r.minutos)) min \(r.terminouBem ? "" : "(fechou sozinho)")
        Memória: \(r.memoria) MB (pico \(r.pico) MB, faltavam \(r.livre) MB para o limite)
        Motor: \(r.motor) MB · Imagens: \(r.imagens) MB · Avisos do iOS: \(r.avisosDoIOS)
        Quadros por segundo: \(String(format: "%.1f", r.quadrosPorSegundo)) · Maior pausa: \(r.piorPausa) ms
        Arquivos: \(r.doAparelho) do iPhone, \(r.baixados) da internet
        """
    }
}

// MARK: - Som

final class Som {
    private let motor = AVAudioEngine()

    init() {
        let formato = AVAudioFormat(commonFormat: .pcmFormatFloat32, sampleRate: 44100, channels: 2, interleaved: true)!
        let fonte = AVAudioSourceNode(format: formato) { _, _, quadros, saida in
            let canais = UnsafeMutableAudioBufferListPointer(saida)
            if let dados = canais[0].mData?.assumingMemoryBound(to: Float.self) { en_som(dados, Int(quadros) * 2) }
            return noErr
        }
        motor.attach(fonte)
        motor.connect(fonte, to: motor.mainMixerNode, format: AVAudioFormat(standardFormatWithSampleRate: 44100, channels: 2))
        // Fone ligado ou retirado: o motor de som para sozinho e precisa ser religado.
        NotificationCenter.default.addObserver(self, selector: #selector(tocar), name: .AVAudioEngineConfigurationChange, object: motor)
    }

    @objc func tocar() {
        DispatchQueue.main.async { [self] in
            try? AVAudioSession.sharedInstance().setCategory(.ambient)
            try? AVAudioSession.sharedInstance().setActive(true)
            if !motor.isRunning { try? motor.start() }
        }
    }

    func parar() { motor.pause() }
}

// MARK: - Tela do jogo

/// Desenha o jogo e recebe o toque e o teclado.
final class Palco: UIView, UIKeyInput {
    override class var layerClass: AnyClass { CAMetalLayer.self }
    override var canBecomeFirstResponder: Bool { true }

    /// Tamanho em que o jogo é desenhado: 600 de altura, o mínimo do cliente, como nas versões anteriores.
    private(set) var tamanho = (largura: UInt32(1020), altura: UInt32(600))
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
        let largura = max(1020, (600 * bounds.width / bounds.height).rounded())
        let altura = (largura * bounds.height / bounds.width).rounded()
        let novo = (largura: UInt32(largura), altura: UInt32(max(600, altura)))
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
    private var aberto = false
    private var fechado = false
    private var pausado = false
    private var recuo: NSLayoutConstraint!
    private let aoSair: (String?) -> Void

    init(medicao: URL, aoSair: @escaping (String?) -> Void) {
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

        let menu = UIButton(type: .system)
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
        avisos.addObserver(self, selector: #selector(pausar), name: UIApplication.willResignActiveNotification, object: nil)
        avisos.addObserver(self, selector: #selector(voltar), name: UIApplication.didBecomeActiveNotification, object: nil)
        avisos.addObserver(self, selector: #selector(faltaMemoria), name: UIApplication.didReceiveMemoryWarningNotification, object: nil)
        avisos.addObserver(self, selector: #selector(moverTeclado), name: UIResponder.keyboardWillChangeFrameNotification, object: nil)
    }

    override func viewDidLayoutSubviews() {
        super.viewDidLayoutSubviews()
        let mudou = palco.medir()
        if aberto, mudou { en_redimensionar(palco.tamanho.largura, palco.tamanho.altura) }
    }

    override func viewDidAppear(_ animated: Bool) {
        super.viewDidAppear(animated)
        guard !aberto, !fechado else { return }
        let camada = Unmanaged.passUnretained(palco.layer).toOpaque()
        if let erro = texto(en_abrir(camada, palco.tamanho.largura, palco.tamanho.altura)) {
            sair("O jogo não abriu: \(erro)")
            return
        }
        aberto = true
        som.tocar()
        UIApplication.shared.isIdleTimerDisabled = true
        let relogio = CADisplayLink(target: self, selector: #selector(quadro))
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

    @objc private func pausar() {
        guard aberto, !pausado else { return }
        pausado = true
        relogio?.isPaused = true
        som.parar()
        en_pausar(true)
        medicao.salvar()
    }

    @objc private func voltar() {
        guard aberto, pausado else { return }
        pausado = false
        en_pausar(false)
        medicao.voltou()
        som.tocar()
        relogio?.isPaused = false
    }

    @objc private func faltaMemoria() { if aberto { medicao.aviso() } }

    @objc private func abrirMenu() {
        medicao.salvar()
        let menu = UIAlertController(title: "Eclipse Ninja 2.0", message: Medicao.descrever(medicao.resumo), preferredStyle: .alert)
        menu.addAction(UIAlertAction(title: "Continuar", style: .cancel))
        menu.addAction(UIAlertAction(title: "Sair do jogo", style: .destructive) { [weak self] _ in self?.sair(nil) })
        present(menu, animated: true)
    }

    private func sair(_ motivo: String?) {
        guard !fechado else { return }
        fechado = true
        aberto = false
        relogio?.invalidate()
        relogio = nil
        som.parar()
        medicao.terminou()
        palco.aoFecharTeclado = {}
        palco.resignFirstResponder()
        en_fechar()
        UIApplication.shared.isIdleTimerDisabled = false
        let aoSair = aoSair
        view.window?.rootViewController?.dismiss(animated: false) { aoSair(motivo) }
    }
}

// MARK: - Entrada

final class EntradaViewController: UIViewController, UITextFieldDelegate {
    private let servidor = UISegmentedControl(items: ["S1 — Origem", "S2 — Penumbra"])
    private let usuario = UITextField()
    private let senha = UITextField()
    private let entrar = UIButton(configuration: .filled())
    private let baixar = UIButton(configuration: .gray())
    private let aviso = UILabel()
    private let progresso = UILabel()
    private let ultima = UILabel()
    private var relogio: Timer?
    private var entrando = false
    private var baixando = false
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
        view.backgroundColor = UIColor(red: 0.07, green: 0.04, blue: 0.06, alpha: 1)
        overrideUserInterfaceStyle = .dark

        servidor.selectedSegmentIndex = UserDefaults.standard.integer(forKey: "servidor")
        usuario.text = UserDefaults.standard.string(forKey: "usuario")
        campo(usuario, "Usuário", .username)
        campo(senha, "Senha", .password)
        senha.isSecureTextEntry = true
        senha.returnKeyType = .go
        entrar.setTitle("Entrar", for: .normal)
        entrar.addTarget(self, action: #selector(tocouEntrar), for: .touchUpInside)
        baixar.setTitle("Baixar arquivos antes", for: .normal)
        baixar.addTarget(self, action: #selector(tocouBaixar), for: .touchUpInside)
        aviso.textColor = .systemOrange
        for rotulo in [aviso, progresso, ultima] {
            rotulo.numberOfLines = 0
            rotulo.font = .preferredFont(forTextStyle: .footnote)
        }
        progresso.textColor = .secondaryLabel
        ultima.textColor = .secondaryLabel

        let titulo = UILabel()
        titulo.text = "Eclipse Ninja 2.0 (protótipo)"
        titulo.font = .preferredFont(forTextStyle: .title2)
        let pilha = UIStackView(arrangedSubviews: [titulo, servidor, usuario, senha, aviso, entrar, baixar, progresso, ultima])
        pilha.axis = .vertical
        pilha.spacing = 10
        pilha.translatesAutoresizingMaskIntoConstraints = false
        let rolagem = UIScrollView()
        rolagem.keyboardDismissMode = .interactive
        rolagem.translatesAutoresizingMaskIntoConstraints = false
        rolagem.addSubview(pilha)
        view.addSubview(rolagem)
        NSLayoutConstraint.activate([
            rolagem.topAnchor.constraint(equalTo: view.topAnchor),
            rolagem.bottomAnchor.constraint(equalTo: view.keyboardLayoutGuide.topAnchor),
            rolagem.leadingAnchor.constraint(equalTo: view.leadingAnchor),
            rolagem.trailingAnchor.constraint(equalTo: view.trailingAnchor),
            pilha.topAnchor.constraint(equalTo: rolagem.contentLayoutGuide.topAnchor, constant: 16),
            pilha.bottomAnchor.constraint(equalTo: rolagem.contentLayoutGuide.bottomAnchor, constant: -16),
            pilha.centerXAnchor.constraint(equalTo: rolagem.frameLayoutGuide.centerXAnchor),
            pilha.widthAnchor.constraint(equalToConstant: 440),
        ])
        mostrarUltima()
        relogio = Timer.scheduledTimer(withTimeInterval: 0.3, repeats: true) { [weak self] _ in self?.atualizar() }

        // Só para a prova automática no simulador: abre o jogo sem conta.
        if ProcessInfo.processInfo.environment["EN_PROVA"] != nil { comecar(servidor: 99, usuario: "", senha: "") }
    }

    private func campo(_ campo: UITextField, _ nome: String, _ tipo: UITextContentType) {
        campo.placeholder = nome
        campo.textContentType = tipo
        campo.borderStyle = .roundedRect
        campo.autocorrectionType = .no
        campo.autocapitalizationType = .none
        campo.delegate = self
    }

    func textFieldShouldReturn(_ campo: UITextField) -> Bool {
        if campo === usuario { senha.becomeFirstResponder() } else { tocouEntrar() }
        return true
    }

    private func mostrarUltima() {
        ultima.text = Medicao.anterior(arquivoDaMedicao).map { "Última partida\n" + Medicao.descrever($0) }
    }

    @objc private func tocouEntrar() {
        let nome = usuario.text?.trimmingCharacters(in: .whitespaces) ?? ""
        guard !nome.isEmpty, let segredo = senha.text, !segredo.isEmpty else {
            aviso.text = "Informe o usuário e a senha."
            return
        }
        UserDefaults.standard.set(nome, forKey: "usuario")
        UserDefaults.standard.set(servidor.selectedSegmentIndex, forKey: "servidor")
        senha.text = ""
        comecar(servidor: UInt32(servidor.selectedSegmentIndex), usuario: nome, senha: segredo)
    }

    private func comecar(servidor: UInt32, usuario: String, senha: String) {
        guard !entrando else { return }
        entrando = true
        entrar.isEnabled = false
        view.endEditing(true)
        // O jogo fica com a internet só para ele.
        en_parar_de_baixar()
        en_entrar(servidor, usuario, senha)
    }

    @objc private func tocouBaixar() {
        if en_numeros().antecipando {
            en_parar_de_baixar()
            return
        }
        let escolha = UIAlertController(
            title: "Baixar arquivos antes",
            message: "Deixe o app aberto e o iPhone no Wi-Fi. Se parar, ele continua de onde estava.",
            preferredStyle: .alert)
        escolha.addAction(UIAlertAction(title: "Principal (sem lutas e histórias)", style: .default) { _ in en_baixar(false) })
        escolha.addAction(UIAlertAction(title: "Tudo (cerca de 9 GB)", style: .default) { _ in en_baixar(true) })
        escolha.addAction(UIAlertAction(title: "Cancelar", style: .cancel))
        present(escolha, animated: true)
    }

    private func atualizar() {
        let n = en_numeros()
        if n.antecipando != baixando {
            baixando = n.antecipando
            if presentedViewController as? JogoViewController == nil { UIApplication.shared.isIdleTimerDisabled = baixando }
            baixar.setTitle(baixando ? "Parar de baixar" : "Baixar arquivos antes", for: .normal)
        }
        if n.antecipando || n.antecipado_total > 0 {
            let falhas = n.antecipado_falhas > 0 ? " · \(n.antecipado_falhas) falharam" : ""
            progresso.text = "Guardado no iPhone: \(mb(n.antecipado)) de \(mb(n.antecipado_total)) MB\(falhas)"
        } else if n.antecipado_falhas > 0 {
            progresso.text = "O download não começou. Confira a internet."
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
            let jogo = JogoViewController(medicao: arquivoDaMedicao) { [weak self] motivo in
                self?.aviso.text = motivo
                self?.entrar.isEnabled = true
                self?.mostrarUltima()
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
        var pasta = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
            .appendingPathComponent("jogo", isDirectory: true)
        try? FileManager.default.createDirectory(at: pasta, withIntermediateDirectories: true)
        var fora = URLResourceValues()
        fora.isExcludedFromBackup = true // são gigabytes que podem ser baixados de novo
        try? pasta.setResourceValues(fora)
        let registro = pasta.appendingPathComponent("registro.txt")
        // O registro da vez passada fica guardado: é nele que está o motivo de uma queda.
        let anterior = pasta.appendingPathComponent("registro-anterior.txt")
        try? FileManager.default.removeItem(at: anterior)
        try? FileManager.default.moveItem(at: registro, to: anterior)
        guard en_preparar(pasta.path, registro.path) else { fatalError("O motor não iniciou") }

        let janela = UIWindow(frame: UIScreen.main.bounds)
        janela.rootViewController = EntradaViewController(pasta: pasta)
        janela.makeKeyAndVisible()
        window = janela
        return true
    }
}
