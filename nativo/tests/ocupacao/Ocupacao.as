// Ocupa a memória com quantidades conhecidas.
// Para refazer o ocupacao.abc: veja src/esquecidos.rs, trocando os nomes.
package jogo {
    public class Peca {
        public var nome:String = "peca";
        public var numero:int = 7;
        public var vizinha:Peca;
    }
}

package {
    import flash.display.BitmapData;
    import flash.display.Shape;
    import flash.display.Sprite;
    import flash.utils.ByteArray;
    import jogo.Peca;

    public class Principal extends Sprite {
        private static var pecas:Array = [];
        private static var bytes:ByteArray = new ByteArray();
        private static var texto:String;
        private static var imagem:BitmapData = new BitmapData(3000, 2000);

        public function Principal() {
            for (var i:int = 0; i < 1000; i++) pecas.push(new Peca());
            bytes.length = 5000000;
            var letras:Array = [];
            for (i = 0; i < 100000; i++) letras.push("ab");
            texto = letras.join("");
            for (i = 0; i < 50; i++) addChild(new Shape());
            new BitmapData(4000, 2000).dispose();
        }
    }
}
