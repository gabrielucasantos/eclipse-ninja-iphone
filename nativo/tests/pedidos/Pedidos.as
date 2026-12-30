// Imita, com os mesmos nomes, as partes do jogo que pedem dados ao servidor. Quem responde é `Servidor`,
// um pedido por quadro. Para refazer o pedidos.abc: veja src/pedidos.rs.
package com.tencent.morefun.framework.base {
    public class Command {
        public var ecode:int;
        private var isEnd:Boolean;
        public function call():void { Servidor.fila.push(this); }
        public function isFinish():Boolean { return isEnd; }
        public function finish():void { isEnd = true; }
        public function responder():void { finish(); }
        public function nome():String { return ""; }
    }
}

package com.tencent.morefun.framework.base {
    public class Servidor {
        public static var fila:Array = [];
        public static var feitos:Array = [];
        // Responde só aos primeiros; os outros ficam sem resposta.
        public static var limite:int = 1000;
        public static function atender():void {
            if (fila.length == 0 || feitos.length >= limite) return;
            var pedido:Command = fila.shift();
            feitos.push(pedido.nome());
            pedido.responder();
        }
        public static function registro(_:int):String { return feitos.join(" "); }
        public static function calar(quantos:int):String { limite = quantos; return ""; }
    }
}

package ninja.model.data {
    public class NinjaInfo {
        public var sequence:int;
        public var id:uint;
        public var level:uint;
        public var detail:Object;
        public var secondAwakenItemInfos:Array = [];
        public var assistCardSkillIdAry:Array = [];
        public function NinjaInfo(sequence:int, id:uint, level:uint, ataque:int) {
            this.sequence = sequence;
            this.id = id;
            this.level = level;
            detail = {attack: {value: ataque}, ninjutsu: {value: ataque}, lifeMax: {value: ataque}};
        }
    }
}

package ninja.model {
    // Quem cria é o plugin da seção Ninjas, que aqui nunca abre.
    public class NinjaModel {
        public static var instance:NinjaModel;
    }
}

package bag.model {
    import com.tencent.morefun.framework.base.Command;
    public class GetBagDataCommand extends Command {
        override public function nome():String { return "bolsa"; }
        override public function responder():void { BagModel.instance.chegar(); finish(); }
    }
}

package bag.model {
    // Como no jogo, ler os itens antes de eles chegarem faz um pedido a cada leitura.
    public class BagModel {
        public static var instance:BagModel = new BagModel();
        private var _items:Vector.<Object>;
        private var _cardItems:Vector.<Object>;
        public function get items():Vector.<Object> {
            if (_items == null) new GetBagDataCommand().call();
            return _items;
        }
        public function chegar():void {
            _items = Vector.<Object>([{id: 10110387, num: 3, name: "Pacote da Sorte"}, {id: 7, num: 1, name: "Bolinho"}]);
            _cardItems = Vector.<Object>([{id: 20400283, num: 25, name: "Kakashi"}]);
        }
    }
}

package base {
    import bag.model.BagModel;
    import ninja.model.NinjaInfo2;
    public class ApplicationData {
        public static var singleton:ApplicationData = new ApplicationData();
        // O jogo guarda o que está no time e o que está no depósito.
        private var ninjas:Object = {list: [], bag: {available: false}, storage: {available: false}};
        public function getModel(nome:String):Object { return nome == "ninja#0" ? ninjas : nome == "bag" ? BagModel.instance : null; }
        public static var nivel:int = 60;
        public var selfInfo:Object = {battlePower: 1234567};
        // Como se o servidor já tivesse avisado de dois ninjas, que também marca a lista como pronta.
        public static function abrir(nivel:int):String {
            ApplicationData.nivel = nivel;
            var model:Object = singleton.ninjas;
            model.bag.available = model.storage.available = true;
            model.list = [new NinjaInfo2(1, 10000101, nivel, 500).ninja, new NinjaInfo2(2, 20, 30, 400).ninja];
            return "";
        }
    }
}

package ninja.model {
    import ninja.model.data.NinjaInfo;
    public class NinjaInfo2 {
        public var ninja:NinjaInfo;
        public function NinjaInfo2(sequence:int, id:uint, level:uint, ataque:int) {
            ninja = new NinjaInfo(sequence, id, level, ataque);
        }
    }
}

package ninja.command {
    import com.tencent.morefun.framework.base.Command;
    import base.ApplicationData;
    import ninja.model.data.NinjaInfo;

    public class RequestNinjaListCommand extends Command {
        private var type:uint;
        private var pull:Boolean;
        public function RequestNinjaListCommand(type:uint, pull:Boolean = false) { this.type = type; this.pull = pull; }
        override public function nome():String { return "ninjas:" + type + ":" + pull; }
        // Só o que está no time vem com os atributos.
        override public function responder():void {
            var model:Object = ApplicationData.singleton.getModel("ninja#0");
            model.bag.available = model.storage.available = true;
            model.list = [new NinjaInfo(1, 10000101, ApplicationData.nivel, 500), new NinjaInfo(2, 20, 60, 400)];
            for (var i:int = 3; i <= 27; i++) model.list.push(new NinjaInfo(i, 100 + i, 50, 0));
            finish();
        }
    }
}

package ninja.command {
    import com.tencent.morefun.framework.base.Command;
    import ninja.model.data.NinjaInfo;

    public class RequestNinjaDetailCommand extends Command {
        public var ninjaSeqArr:Array;
        public var ninjaInfos:Vector.<NinjaInfo>;
        public function RequestNinjaDetailCommand(seqs:Array) { ninjaSeqArr = seqs; }
        override public function nome():String { return "detalhes:" + ninjaSeqArr.length; }
        override public function responder():void {
            ninjaInfos = new Vector.<NinjaInfo>();
            for each (var seq:int in ninjaSeqArr) ninjaInfos.push(new NinjaInfo(seq, 100 + seq, 50, 1000 + seq));
            finish();
        }
    }
}

package tactic.model {
    public class TacticModel {
        public static var singleton:TacticModel = new TacticModel();
        public var listas:Object = {1: {list: []}};
        public function getUniqueModel(type:uint):Object { return listas[type]; }
    }
}

package tactic.command {
    import com.tencent.morefun.framework.base.Command;
    import tactic.model.TacticModel;

    public class TacticQueryCommand extends Command {
        private var type:uint;
        public function TacticQueryCommand(type:uint) { this.type = type; }
        override public function nome():String { return "taticas:" + type; }
        override public function responder():void {
            var posicoes:Array = [];
            for (var i:int = 0; i < 9; i++) posicoes.push({type: 2, addition: 10 * i, additionPercent: 0});
            TacticModel.singleton.getUniqueModel(type).list = [{name: "Lobo", level: 3, positions: posicoes}];
            finish();
        }
    }
}

package majorRole.commands {
    import com.tencent.morefun.framework.base.Command;
    import majorRole.model.TalentSkillManager;

    public class RequestGetTalentCommand extends Command {
        private var pagina:int;
        public function RequestGetTalentCommand(pagina:int) { this.pagina = pagina; }
        override public function nome():String { return "talentos"; }
        override public function responder():void {
            var quatro:Array = [], doze:Array = [];
            for (var i:int = 1; i <= 12; i++) {
                if (i <= 4) quatro.push({id: i, unlockLevel: 1});
                doze.push({id: 10 + i, unlockLevel: 1});
            }
            TalentSkillManager.instance.talentDict[pagina] = {beast: 0, talentPageData: {
                specialGroupData: {skillDatas: quatro},
                normalGroupData: {skillDatas: quatro},
                skillGroupDatas: [{skillDatas: doze}]
            }};
            finish();
        }
    }
}

package majorRole.model {
    import majorRole.commands.RequestGetTalentCommand;

    public class TalentSkillManager {
        public static var instance:TalentSkillManager = new TalentSkillManager();
        public var currentTalentPage:int = 0;
        public var talentDict:Object = {0: {}, 19: {}};
        public function getTalentAndListen(type:int, listener:Function, refresh:Boolean):Array {
            var pagina:int = type == 24 ? 19 : 0;
            if (listener == null && refresh && !talentDict[pagina].talentPageData) new RequestGetTalentCommand(pagina).call();
            return [];
        }
    }
}

package ninjaAid.commands {
    import com.tencent.morefun.framework.base.Command;

    public class QueryNinjaAidCommand extends Command {
        public var rsp:Object;
        private var type:int;
        public function QueryNinjaAidCommand(type:int = 1, ninja:int = 0) { this.type = type; }
        override public function nome():String { return "ajuda:" + type; }
        override public function responder():void {
            rsp = {ninjaList: [
                {ninjaId: 11, unlockFlag: true, skillInfo: {lvl: 4}},
                {ninjaId: 12, unlockFlag: false, skillInfo: {lvl: 1}}
            ]};
            finish();
        }
    }
}

package rank.command {
    import com.tencent.morefun.framework.base.Command;

    // Só carrega o plugin do ranking: o jogo nunca termina este pedido com o tipo 0.
    public class RequestRankDataCommand extends Command {
        public function RequestRankDataCommand(type:uint, category:String) {}
        override public function nome():String { return "plugin"; }
        override public function responder():void {}
    }
}

package com.tencent.morefun.naruto.plugin.rank.command {
    import com.tencent.morefun.framework.base.Command;

    public class RequestRankInfoCommand extends Command {
        public var model:Object;
        private var type:uint;
        private var category:String;
        public function RequestRankInfoCommand(type:uint, category:String) { this.type = type; this.category = category; }
        override public function nome():String { return "ranking:" + type + ":" + category; }
        // O jogador é o vigésimo.
        override public function responder():void {
            var list:Array = [];
            for (var i:int = 1; i <= 30; i++) list.push({order: i, key: {uin: 3000000000 + i, roleId: 1, svrId: 7}});
            model = {list: list, rank: {order: 20}};
            finish();
        }
    }
}

package user.command {
    import com.tencent.morefun.framework.base.Command;

    public class GetOtherUserInfoCommand extends Command {
        public var data:Object;
        private var pedido:String;
        private var uin:uint;
        public function GetOtherUserInfoCommand(uin:uint, role:uint, server:uint, type:int) {
            this.uin = uin;
            pedido = [uin - 3000000000, role, server, type].join("/");
        }
        override public function nome():String { return pedido; }
        // Mostra cinco ninjas, mas só quatro estão no time. O terceiro não deixa ver.
        override public function responder():void {
            if (uin == 3000000003) ecode = 5;
            else data = {
                roleTalentAwakenSkill: 111, roleTalentCommonSkill: 101, roleTalentSkill: [116, 0, 621],
                ninjaInfos: [{id: 10000201, sequence: 0}, {id: 20, sequence: 2}, {id: 30, sequence: 3}, {id: 100 + uin % 100, sequence: 4}, {id: 99, sequence: 5}],
                formationInfo: {id: 9, arranges: [{sequence: 0, location: 8}, {sequence: 2, location: 0}, {sequence: 3, location: 4}, {sequence: 4, location: 2}]}
            };
            finish();
        }
    }
}

package exam.conf {
    public class ExamConf {
        public static function findLevelData(andar:int):Object {
            return andar > 700 ? null : {enemyIds: Vector.<uint>([andar, 11011701, 0, 0]), battlePower: 10 * andar};
        }
    }
}

package exam.cmd {
    import com.tencent.morefun.framework.base.Command;

    public class GetExamInfoCommand extends Command {
        public static var andar:int = 541;
        public var updateView:Boolean;
        public var data:Object, levelData:Object;
        public function GetExamInfoCommand(updateView:Boolean) { this.updateView = updateView; }
        override public function nome():String { return "exame:" + updateView; }
        // Depois do 700 o jogo não acha o andar. Os lugares sem inimigo vêm com 0.
        override public function responder():void {
            data = {currentLevel: andar};
            if (andar <= 700) levelData = {enemyIds: Vector.<uint>([11015321, 11011701, 0, 0]), battlePower: 1800000};
            finish();
        }
    }
}

package serverProto.frogPractice {
    public class ProtoFrogPracticeReq { public var chapterId:int, pageId:int, type:int = -1; }
}

package serverProto.frogPractice {
    public class ProtoFrogPracticeRsp {
        public var ret:Object;
        public var frogList:Array = [];
        public var hasFight:Boolean, oilControlAvalabile:Boolean;
        public var frogGroupHands:int, naturalAbsorption:int, ninjutsuPractice:int, xianFaTiaoHeState:int;
    }
}

package base {
    import flash.utils.Dictionary;
    public class GameServer {
        private var m_callBackProtocolMap:Dictionary = new Dictionary();
        public function registerBusy(cmd:uint, ignora:Boolean, repete:Boolean):void {}
        public function addProtocolListener(cmd:uint, ouve:Function, priority:int = 0):void {
            if (!m_callBackProtocolMap[cmd]) m_callBackProtocolMap[cmd] = [];
            m_callBackProtocolMap[cmd].push({callback: ouve, priority: priority});
        }
        public function removeProtocolListener(cmd:uint, ouve:Function):void {
            var lista:Array = m_callBackProtocolMap[cmd];
            for (var i:int = lista.length - 1; i >= 0; i--) if (lista[i].callback == ouve) lista.splice(i, 1);
        }
        public function quantos():int {
            var total:int = 0;
            for each (var lista:Array in m_callBackProtocolMap) total += lista.length;
            return total;
        }
    }
}

package base {
    import com.tencent.morefun.framework.base.Command;
    import com.tencent.morefun.framework.base.Servidor;
    // O Monte Myoboku: o primeiro treino diz que só o segundo já abriu, e o segundo está na luta do fim da página.
    public class Mensagem extends Command {
        private var id:uint;
        private var pedido:Object, resposta:Object;
        public function Mensagem(id:uint, pedido:Object, resposta:Object) { this.id = id; this.pedido = pedido; this.resposta = resposta; }
        override public function nome():String { return id + ":" + pedido.type + ":" + pedido.pageId; }
        override public function responder():void {
            resposta.oilControlAvalabile = true;
            resposta.hasFight = pedido.type == 1;
            for (var i:int = 1; i <= 3; i++) {
                resposta.frogList.push({key: {chapterId: 1, pageId: 4 + pedido.type, nodeId: i}, flag: i == 1 || pedido.type == 1 ? 2 : 0, needMaterial: 10 * i, property: {speed: i, hpUlimit: 100}});
            }
            resposta.ret = {code: 0, msg: ""};
        }
    }
}

package base {
    import com.tencent.morefun.framework.base.Servidor;
    public class ProtocalUtil {
        public static var instance:ProtocalUtil = new ProtocalUtil();
        private var _gameServer:GameServer = new GameServer();
        public function sendMessage(id:uint, pedido:Object, resposta:Object, dados:Object, repete:Boolean = true, conexao:int = 0):void {
            if (_gameServer.quantos() != 1) throw new Error("sem ouvinte");
            Servidor.fila.push(new Mensagem(id, pedido, resposta));
        }
        public function ouvintes():int { return _gameServer.quantos(); }
    }
}

package {
    import flash.display.MovieClip;
    import flash.events.Event;
    import com.tencent.morefun.framework.base.Servidor;
    import base.ApplicationData;
    import base.ProtocalUtil;
    import serverProto.frogPractice.ProtoFrogPracticeReq;
    import serverProto.frogPractice.ProtoFrogPracticeRsp;
    import ninja.model.NinjaModel;
    import ninja.command.RequestNinjaListCommand;
    import ninja.command.RequestNinjaDetailCommand;
    import tactic.command.TacticQueryCommand;
    import ninjaAid.commands.QueryNinjaAidCommand;
    import rank.command.RequestRankDataCommand;
    import com.tencent.morefun.naruto.plugin.rank.command.RequestRankInfoCommand;
    import user.command.GetOtherUserInfoCommand;
    import exam.cmd.GetExamInfoCommand;
    import exam.conf.ExamConf;

    public class Principal extends MovieClip {
        private static var usadas:Array = [NinjaModel, RequestNinjaListCommand, RequestNinjaDetailCommand, TacticQueryCommand, QueryNinjaAidCommand, RequestRankDataCommand, RequestRankInfoCommand, GetOtherUserInfoCommand, ProtoFrogPracticeReq, ProtoFrogPracticeRsp, ExamConf];
        public function Principal() { addEventListener(Event.ENTER_FRAME, function(_:Event):void { Servidor.atender(); }); }
        public static function registro(_:int):String { return Servidor.registro(0); }
        public static function noAndar(andar:int):String { GetExamInfoCommand.andar = andar; return ""; }
        public static function calar(quantos:int):String { return Servidor.calar(quantos); }
        public static function abrir(nivel:int):String { return ApplicationData.abrir(nivel); }
        public static function ouvintes(_:int):String { return "" + ProtocalUtil.instance.ouvintes(); }
    }
}
