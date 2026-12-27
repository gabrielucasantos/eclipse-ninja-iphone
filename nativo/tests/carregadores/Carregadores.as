// Imita os jeitos de o jogo esquecer um Loader na memória.
// Para refazer o carregadores.abc: veja src/esquecidos.rs, trocando os nomes.
package jogo {
    import flash.display.Loader;

    public class Arquivo {
        private var _loader:Loader = new Loader();
        public function get loader():Loader { return _loader; }
    }
}

package jogo {
    import flash.utils.Dictionary;

    public class Guardados {
        private static var _arquivos:Dictionary = new Dictionary();
        private static var _fila:Array = [];

        public static function guardar(url:String):Arquivo {
            _arquivos[url] = new Arquivo();
            return _arquivos[url];
        }
        public static function enfileirar(o:Object):void { _fila.push(o); }
    }
}

package jogo {
    import flash.display.Loader;
    import flash.events.Event;

    public class Janela {
        private var conteudo:Loader = new Loader();
        public function abriu(e:Event):void {}
    }
}

package {
    import flash.display.Loader;
    import flash.display.Sprite;
    import flash.events.EventDispatcher;
    import flash.utils.ByteArray;
    import flash.utils.setTimeout;
    import jogo.Guardados;
    import jogo.Janela;

    public class Principal extends Sprite {
        private static var avisos:EventDispatcher = new EventDispatcher();
        // Um SWF vazio de 23 bytes.
        private static const VAZIO:Array = [0x46, 0x57, 0x53, 10, 23, 0, 0, 0, 0, 0, 30, 1, 0, 0x44, 0x11, 8, 0, 0, 0, 0x40, 0, 0, 0];

        public function Principal() {
            var bytes:ByteArray = new ByteArray();
            for each (var b:int in VAZIO) bytes.writeByte(b);
            Guardados.guardar("assets/som/a.swf?v=1").loader.loadBytes(bytes);
            Guardados.guardar("assets/som/b.swf?v=1").loader.loadBytes(bytes);
            Guardados.enfileirar(new Loader());
            avisos.addEventListener("pronto", new Janela().abriu);
            esperar(new Loader());
            // Este ninguém segura, e o seguinte está na tela.
            new Loader();
            addChild(new Loader());
        }

        private function esperar(loader:Loader):void {
            setTimeout(function():void { loader.unload(); }, 1000000);
        }
    }
}
