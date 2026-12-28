// Imita, com os mesmos nomes, os comandos da formação. `Servidor` responde um por quadro e recusa o que o app nunca
// deve pedir: pôr em casa ocupada, tirar o principal e passar de quatro. Para refazer o aplicar.abc: veja src/esquecidos.rs.
package com.tencent.morefun.framework.base {
    public class Command {
        public var ecode:int;
        public var errorCode:int;
        public var formation:Object;
        private var isEnd:Boolean;
        public function call():void { Servidor.fila.push(this); }
        public function isFinish():Boolean { return isEnd; }
        public function finish():void { isEnd = true; }
        public function responder():void { finish(); }
    }
}

package com.tencent.morefun.framework.base {
    public class Servidor {
        public static var fila:Array = [];
        public static var feitos:Array = [];
        public static var limite:int = 1000;
        public static var mexidas:int;
        public static var recusa:int;
        public static var trava:int = 1000;
        public static var perde:int;
        public static var sinal:int = 1;
        // O principal é o 0. Ele e o 2 estão um na casa que o outro vai querer.
        public static var casas:Object = {0: 8, 2: 2, 3: 5, 4: 1};
        private static const VEZES:Array = [2, 5, 8, 1, 4, 7, 0, 3, 6];

        public static function atender():void {
            if (fila.length == 0 || limite <= 0) return;
            limite--;
            fila.shift().responder();
        }
        public static function formacao():Object {
            var arranges:Array = [];
            for (var quem:String in casas) {
                var id:uint = int(quem) == 0 ? 10000101 : int(quem) * 10;
                arranges.push({ninjaId: id, sequence: int(quem), location: casas[quem], order: sinal * (1 + VEZES.indexOf(casas[quem])) + 10});
            }
            return {arranges: arranges, maxFormationNum: 4};
        }
        // 0 se deu certo.
        public static function mexer(cmd:uint, quem:uint, casa:uint):int {
            mexidas++;
            if (mexidas == recusa || mexidas >= trava) return 77;
            var quantos:int = 0;
            for (var outro:String in casas) {
                quantos++;
                if (cmd == 0 && casas[outro] == casa) return 78;
            }
            if (cmd == 1) {
                if (quem == 0 || casas[quem] == undefined) return 79;
                delete casas[quem];
            } else {
                if (casas[quem] == undefined && quantos >= 4) return 80;
                casas[quem] = casa;
            }
            return mexidas == perde ? 1 : 0;
        }
        public static function registro():String {
            var lista:Array = [];
            for (var quem:String in casas) lista.push(quem + ":" + casas[quem]);
            return feitos.join(" ") + " | " + lista.sort().join(" ");
        }
    }
}

package base {
    public class ApplicationData {
        public static var singleton:ApplicationData = new ApplicationData();
        public static var tema:Object = {arena_theme_info: null};
        public function getModel(nome:String):Object { return nome == "arena.IArena" ? tema : null; }
    }
}

package ninja.command {
    import com.tencent.morefun.framework.base.Command;
    import com.tencent.morefun.framework.base.Servidor;
    public class OperateFormationCommand extends Command {
        private var cmd:uint, sequence:uint, location:uint, id:uint;
        public function OperateFormationCommand(cmd:uint, sequence:uint, location:uint, id:uint, ninjaSourceType:int = -1) {
            this.cmd = cmd;
            this.sequence = sequence;
            this.location = location;
            this.id = id;
        }
        override public function responder():void {
            Servidor.feitos.push(cmd == 1 ? "tira:" + sequence + ":" + id : "poe:" + sequence + ":" + location + ":" + id);
            errorCode = Servidor.mexer(cmd, sequence, location);
            if (errorCode == 0) formation = Servidor.formacao();
            finish();
        }
    }
}

package ninja.command {
    import com.tencent.morefun.framework.base.Command;
    import com.tencent.morefun.framework.base.Servidor;
    public class RequestFormationCommand extends Command {
        private var id:uint;
        public function RequestFormationCommand(id:uint) { this.id = id; }
        override public function responder():void {
            Servidor.feitos.push("ve:" + id);
            formation = Servidor.formacao();
            finish();
        }
    }
}

package ninja.command {
    import com.tencent.morefun.framework.base.Command;
    import com.tencent.morefun.framework.base.Servidor;
    public class RequestFormationTroopCommand extends Command {
        public var packageNinjas:Array = [];
        public var storageNinjas:Array = [];
        private var sourceType:int;
        public function RequestFormationTroopCommand(sourceType:int, flag:int = 2, formationType:int = -1) { this.sourceType = sourceType; }
        private static function ninja(id:uint, sequence:uint, lado:int = 1):Object {
            return {id: id, sequence: sequence, cfg: {occupyWidth: lado, occupyHeight: lado}};
        }
        override public function responder():void {
            Servidor.feitos.push("tudo:" + sourceType);
            packageNinjas = [ninja(10000101, 0), ninja(20, 2), ninja(30, 3), ninja(40, 4)];
            storageNinjas = [ninja(50, 5), ninja(60, 6), ninja(70, 7), ninja(80, 8, 2)];
            // No jogo pode vir uma formação velha, e sem erro nenhum.
            formation = {arranges: [{ninjaId: 70, sequence: 7, location: 0, order: 1}], maxFormationNum: 4};
            finish();
        }
    }
}

package {
    import flash.display.MovieClip;
    import flash.events.Event;
    import base.ApplicationData;
    import com.tencent.morefun.framework.base.Servidor;
    import ninja.command.OperateFormationCommand;
    import ninja.command.RequestFormationCommand;
    import ninja.command.RequestFormationTroopCommand;

    public class Principal extends MovieClip {
        private static var usadas:Array = [OperateFormationCommand, RequestFormationCommand, RequestFormationTroopCommand];
        public function Principal() { addEventListener(Event.ENTER_FRAME, function(_:Event):void { Servidor.atender(); }); }
        public static function registro(_:int):String { return Servidor.registro(); }
        public static function recusar(vez:int):String { Servidor.recusa = vez; return ""; }
        public static function travar(vez:int):String { Servidor.trava = vez; return ""; }
        public static function perder(vez:int):String { Servidor.perde = vez; return ""; }
        public static function calar(quantos:int):String { Servidor.limite = quantos; return ""; }
        public static function tema(id:int):String { ApplicationData.tema.arena_theme_info = {arenaThemeId: id}; return ""; }
        public static function esvaziar(_:int):String { Servidor.casas = {}; return ""; }
        public static function inverter(_:int):String { Servidor.sinal = -1; return ""; }
    }
}
