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

final class JogoViewController: UIViewController, WKNavigationDelegate, WKScriptMessageHandler {
    private var web: WKWebView!
    private var inicio = Date()
    private var memoria = 0
    private var pico = 0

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

    private func incluir(_ nome: String, _ momento: WKUserScriptInjectionTime, em config: WKWebViewConfiguration) {
        guard let url = Bundle.main.url(forResource: nome, withExtension: "js"),
              let codigo = try? String(contentsOf: url, encoding: .utf8) else {
            fatalError("Falta o arquivo \(nome).js no app")
        }
        config.userContentController.addUserScript(
            WKUserScript(source: codigo, injectionTime: momento, forMainFrameOnly: true))
    }

    private func abrir() {
        inicio = Date()
        memoria = 0
        pico = 0
        web.load(URLRequest(url: endereco))
    }

    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) {
        guard let valor = message.body as? NSNumber else { return }
        memoria = valor.intValue
        pico = max(pico, memoria)
    }

    // O iOS encerrou a página: em vez de voltar calado ao login, mostra os números da queda.
    func webViewWebContentProcessDidTerminate(_ webView: WKWebView) {
        let minutos = Int(Date().timeIntervalSince(inicio) / 60)
        avisar("O iOS fechou o jogo",
               "Tempo aberto: \(minutos) min\nMemória do jogo: \(memoria) MB\nPico: \(pico) MB\n\nTire um print desta tela.")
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
