import UIKit
import WebKit

private let endereco = URL(string: "https://eclipseninja-teste.duckdns.org/launcher/jogar/")!

@main
final class AppDelegate: UIResponder, UIApplicationDelegate {
    func application(_ application: UIApplication,
                     configurationForConnecting session: UISceneSession,
                     options: UIScene.ConnectionOptions) -> UISceneConfiguration {
        let config = UISceneConfiguration(name: nil, sessionRole: session.role)
        config.delegateClass = SceneDelegate.self
        return config
    }
}

final class SceneDelegate: UIResponder, UIWindowSceneDelegate {
    var window: UIWindow?

    func scene(_ scene: UIScene, willConnectTo session: UISceneSession, options: UIScene.ConnectionOptions) {
        guard let cena = scene as? UIWindowScene else { return }
        let janela = UIWindow(windowScene: cena)
        janela.rootViewController = JogoViewController()
        janela.makeKeyAndVisible()
        window = janela
        UIApplication.shared.isIdleTimerDisabled = true // a tela não apaga durante o jogo
    }
}

/// Entrega à página o Ruffle corrigido que vem dentro do app (a página só aceita arquivos do próprio site).
final class MotorHandler: NSObject, WKScriptMessageHandlerWithReply {
    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage,
                               replyHandler: @escaping @MainActor @Sendable (Any?, String?) -> Void) {
        guard let url = Bundle.main.url(forResource: "motor", withExtension: "wasm"),
              let dados = try? Data(contentsOf: url) else {
            replyHandler(nil, "motor.wasm ausente")
            return
        }
        replyHandler(dados.base64EncodedString(), nil)
    }
}

final class JogoViewController: UIViewController, WKNavigationDelegate, WKScriptMessageHandler {
    private var web: WKWebView!
    private var inicio = Date()
    private var memoria = 0
    private var uso = 0
    private var texturas = 0
    private var picoTexturas = 0
    private var motor = "?"

    override var prefersStatusBarHidden: Bool { true }
    override var prefersHomeIndicatorAutoHidden: Bool { true }
    override var supportedInterfaceOrientations: UIInterfaceOrientationMask { .landscape }

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = .black

        let config = WKWebViewConfiguration()
        // Exigido pelo iOS para o site poder usar service worker (ver WKAppBoundDomains no Info.plist).
        config.limitsNavigationsToAppBoundDomains = true
        config.allowsInlineMediaPlayback = true
        config.mediaTypesRequiringUserActionForPlayback = []
        config.userContentController.add(self, name: "memoria")
        config.userContentController.addScriptMessageHandler(MotorHandler(), contentWorld: .page, name: "motor")
        incluir("motor", .atDocumentStart, em: config) { "window.eclipseMotor = function () {\n\($0)\n};" }
        incluir("leve", .atDocumentStart, em: config)
        incluir("celular", .atDocumentEnd, em: config)

        web = WKWebView(frame: .zero, configuration: config)
        web.navigationDelegate = self
        web.isOpaque = false
        web.backgroundColor = .black
        web.scrollView.bounces = false
        web.scrollView.contentInsetAdjustmentBehavior = .never
        web.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(web)
        NSLayoutConstraint.activate([
            web.topAnchor.constraint(equalTo: view.topAnchor),
            web.bottomAnchor.constraint(equalTo: view.bottomAnchor),
            web.leadingAnchor.constraint(equalTo: view.safeAreaLayoutGuide.leadingAnchor),
            web.trailingAnchor.constraint(equalTo: view.safeAreaLayoutGuide.trailingAnchor),
        ])
        abrir()
    }

    private func incluir(_ nome: String, _ momento: WKUserScriptInjectionTime, em config: WKWebViewConfiguration,
                         ajustar: (String) -> String = { $0 }) {
        guard let url = Bundle.main.url(forResource: nome, withExtension: "js"),
              let codigo = try? String(contentsOf: url, encoding: .utf8) else {
            fatalError("Falta o arquivo \(nome).js no app")
        }
        config.userContentController.addUserScript(
            WKUserScript(source: ajustar(codigo), injectionTime: momento, forMainFrameOnly: true))
    }

    private func abrir() {
        inicio = Date()
        memoria = 0
        uso = 0
        texturas = 0
        picoTexturas = 0
        web.load(URLRequest(url: endereco))
    }

    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) {
        guard let dados = message.body as? [String: Any], let valor = dados["mb"] as? NSNumber else { return }
        memoria = valor.intValue
        motor = dados["motor"] as? String ?? "?"
        uso = (dados["uso"] as? NSNumber)?.intValue ?? 0
        texturas = (dados["texturas"] as? NSNumber)?.intValue ?? 0
        picoTexturas = max(picoTexturas, texturas)
    }

    // O iOS encerrou a página: em vez de voltar calado ao login, mostra os números da queda.
    func webViewWebContentProcessDidTerminate(_ webView: WKWebView) {
        let minutos = Int(Date().timeIntervalSince(inicio) / 60)
        avisar("O iOS fechou o jogo",
               "Tempo aberto: \(minutos) min\nMemória em uso: \(uso) MB\nReservada: \(memoria) MB\nImagens: \(texturas) MB (pico \(picoTexturas) MB)\nMotor: \(motor)\n\nTire um print desta tela.")
    }

    func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) {
        avisar("Não abriu", error.localizedDescription)
    }

    private func avisar(_ titulo: String, _ texto: String) {
        guard presentedViewController == nil else { return }
        let alerta = UIAlertController(title: titulo, message: texto, preferredStyle: .alert)
        alerta.addAction(UIAlertAction(title: "Abrir de novo", style: .default) { [weak self] _ in self?.abrir() })
        present(alerta, animated: true)
    }
}
