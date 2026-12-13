use savefile::prelude::*;
use std::collections::HashMap;
use std::fs::File;
use std::io;
use std::io::{Read, Write, stdin};
use std::sync::{Arc, Mutex};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut filenames: Vec<String> = vec![];
    let mut out = io::stdout();
    loop {
        print!("Enter assembly file name (blank to quit): ");
        out.flush()?;
        let mut outstring = String::new();
        stdin().read_line(&mut outstring)?;
        let outstring = outstring.trim_end_matches(['\r', '\n']).to_string();
        if outstring.is_empty() {
            break;
        }
        filenames.push(outstring.to_owned());
    }
    let mut parser = Parser::new();
    for filename in filenames.into_iter() {
        parser.load(&filename)?;
    }
    let mut binfiles: Vec<String> = vec![];
    loop {
        print!("Enter binary file name (blank to quit): ");
        out.flush()?;
        let mut outstring = String::new();
        stdin().read_line(&mut outstring)?;
        let outstring = outstring.trim_end_matches(['\r', '\n']).to_string();
        if outstring.is_empty() {
            break;
        }
        binfiles.push(outstring.to_owned());
    }

    for binfile in binfiles.into_iter() {
        parser.link(&binfile)?;
    }

    parser.assemble()?;

    let mut outfile = String::new();
    print!("Enter output file name: ");
    out.flush()?;
    stdin().read_line(&mut outfile)?;
    let outfile = outfile.trim_end_matches(['\r', '\n']).to_string();
    let mut binstring: String = outfile.clone();
    binstring.push_str(".bin");

    parser.save(&binstring)?;
    println!("Saved binary opcode output to ./{}", binstring);

    let mut labelstring: String = outfile.clone();
    labelstring.push_str(".label");
    let mut varstring: String = outfile.clone();
    varstring.push_str(".var");

    save_file(labelstring, 0, &parser.get_labels())?;
    save_file(varstring, 0, &parser.get_variables())?;

    print!("Select file to run (blank to quit): ");
    out.flush()?;
    let mut outstring = String::new();
    stdin().read_line(&mut outstring)?;
    let outfile = outstring.trim_end_matches(['\r', '\n']).to_string();

    let mut root = Node::blank();
    root.load(&outfile)?;

    let mut data: Vec<u64> = vec![];

    loop {
        print!("Enter u64 value for initial data (blank to quit): ");
        out.flush()?;
        let mut outint: String = "".to_owned();
        stdin().read_line(&mut outint)?;
        let outint = outint.trim_end_matches(['\r', '\n']).to_string();
        if outint.is_empty() {
            break;
        }
        data.push(outint.parse::<u64>()?);
    }

    root.run(data);

    Ok(())
}

struct Parser {
    labels: HashMap<String, u64>,
    binary: Vec<u64>,
    assembly: String,
    variables: HashMap<String, u64>,
    offset: u64,
    frames: HashMap<String, (u64, u64)>,
}

impl Parser {
    pub fn new() -> Parser {
        Parser {
            labels: HashMap::new(),
            binary: vec![],
            assembly: String::new(),
            variables: HashMap::new(),
            offset: 0,
            frames: HashMap::new(),
        }
    }

    pub fn link(&mut self, filename: &String) -> Result<(), Box<dyn std::error::Error>> {
        self.offset = self.binary.len() as u64;
        let mut bin_name = filename.clone();
        bin_name.push_str(".bin");
        let mut binfile = File::open(&bin_name)?;
        let mut readbytes = Vec::new();
        binfile.read_to_end(&mut readbytes)?;

        let mut parsed_vals = vec![];
        for chunk in readbytes.chunks(8) {
            if chunk.len() == 8 {
                let arr: [u8; 8] = chunk.try_into()?;
                parsed_vals.push(u64::from_be_bytes(arr));
            }
        }

        self.binary.append(&mut parsed_vals);
        let mut label_name = filename.clone();
        label_name.push_str(".label");
        let label_dict: HashMap<String, u64> = load_file(label_name, 0)?;

        let mut variable_name = filename.clone();
        variable_name.push_str(".var");
        let variable_dict: HashMap<String, u64> = load_file(variable_name, 0)?;

        let mut frame_name = filename.clone();
        frame_name.push_str(".frame");
        let frame_dict: HashMap<String, (u64, u64)> = load_file(frame_name, 0)?;

        self.load_labels(label_dict);
        self.load_variables(variable_dict);
        self.load_frames(frame_dict);
        Ok(())
    }

    pub fn get_labels(&self) -> HashMap<String, u64> {
        self.labels.clone()
    }

    pub fn get_variables(&self) -> HashMap<String, u64> {
        self.variables.clone()
    }

    fn load_labels(&mut self, dict: HashMap<String, u64>) {
        let binding = dict.clone();
        let keys = binding.keys();
        for key in keys {
            if let Some(val) = self.labels.get_mut(key) {
                *val += self.offset;
            };
        }
        self.labels.extend(dict.into_iter());
    }

    fn load_variables(&mut self, dict: HashMap<String, u64>) {
        let binding = dict.clone();
        let keys = binding.keys();
        for key in keys {
            if let Some(val) = self.variables.get_mut(key) {
                *val += self.offset;
            };
        }
        self.variables.extend(dict.into_iter());
    }

    fn load_frames(&mut self, dict: HashMap<String, (u64, u64)>) {
        let binding = dict.clone();
        let keys = binding.keys();
        for key in keys {
            if let Some(val) = self.frames.get_mut(key) {
                val.0 += self.offset;
            };
        }
        self.frames.extend(dict.into_iter());
    }

    pub fn assemble(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        let read: Vec<String> = self.assembly.split('\n').map(|s| s.to_string()).collect();
        let lines: Vec<&str> = read.iter().map(|s| s.as_str()).collect();
        self.preprocess()?;
        for line in lines {
            self.parse(line)?;
        }
        Ok(())
    }

    pub fn load(&mut self, filename: &String) -> Result<(), Box<dyn std::error::Error>> {
        let mut name = filename.clone();
        name.push_str(".asm");
        let mut infile = File::open(name)?;
        infile.read_to_string(&mut self.assembly)?;
        Ok(())
    }

    pub fn get(&self) -> Vec<u64> {
        self.binary.clone()
    }

    pub fn save(&self, filename: &String) -> Result<(), Box<dyn std::error::Error>> {
        let out_name = filename.clone();
        //out_name.push_str(".bin");
        let mut outfile = File::create(out_name)?;
        let mut outvec: Vec<u8> = vec![];
        for num in self.get() {
            outvec.append(&mut Vec::from(num.to_be_bytes()));
        }
        outfile.write_all(&outvec)?;
        Ok(())
    }

    fn preprocess(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        let mut length = self.binary.len();
        for line in self.assembly.split("\n") {
            let instructions: Vec<&str> = line.split(' ').collect();
            if instructions[0] == "LABEL" {
                self.labels
                    .insert(instructions[1].to_string(), length as u64);
            } else if instructions[0] == "VAR" {
                length += 1;
                self.variables
                    .insert(instructions[1].to_string(), length as u64);
            } else if instructions[0] == "PUSH"
                || instructions[0] == "JMP"
                || instructions[0] == "JZ"
                || instructions[0] == "CALL"
                || instructions[0] == "PUSHVAR"
                || instructions[0] == "POPVAR"
            {
                length += 1
            } else if instructions[0] == "GETFRAME" || instructions[0] == "SETFRAME" {
                length += 2;
            } else if instructions[0] == "FRAME" {
                length += 1;
                self.frames.insert(
                    instructions[1].to_string(),
                    (length as u64, instructions[2].parse::<u64>()?),
                );
                length += instructions[2].parse::<usize>()?;
            }
            length += 1;
        }
        Ok(())
    }

    pub fn parse(&mut self, line: &str) -> Result<(), Box<dyn std::error::Error>> {
        let instructions: Vec<&str> = line.split(' ').collect();
        let mut output: Vec<u64> = vec![];
        match instructions[0] {
            "SKIP" => output.push(0x00), //does nothing
            "HALT" => output.push(0x01), //halts program
            "HLT" => output.push(0x01),  //same, incase different convention assumed
            "PSH0" => output.push(0x02), //just add zero

            "ADD" => output.push(0x10), //u64 addition
            "SUB" => output.push(0x11), //u64 subtraction
            "MUL" => output.push(0x12), //u64 multiply
            "DIV" => output.push(0x13), //u64 division

            "AND" => output.push(0x14), //bitwise and, use for simd and u64
            "OR" => output.push(0x15),  //bitwise or, use for simd and u64
            "XOR" => output.push(0x16), //bitwise xor, use for simd and u64
            "NOT" => output.push(0x17), //bitwise not, use for simd and u64

            "SHL" => output.push(0x18), //bitshift for u64
            "SHR" => output.push(0x19), //bitshift for u64

            //floating point math; treats u64 on stack as a set
            //of bytes that make up an f64 in memory
            "FADD" => output.push(0x1A),
            "FSUB" => output.push(0x1B),
            "FMUL" => output.push(0x1C),
            "FDIV" => output.push(0x1D),

            //convert u64 to equivalent f64 and f64 to closest u64
            //always stored as u64 on stack or in var, make sure to convert or use correct operations
            "ITOF" => output.push(0x1E), //int to float
            "FTOI" => output.push(0x1F), //float to int

            //'simd' instructions; no conversion, 8u8 arrays
            "SADD" => output.push(0x20),
            "SSUB" => output.push(0x21),
            "SMUL" => output.push(0x22),
            "SDIV" => output.push(0x23),

            //Shifts, change element around (8u8)
            "SSHR" => output.push(0x24),
            "SSHL" => output.push(0x25),
            "SFLP" => output.push(0x26),
            "SSUM" => output.push(0x27),
            "SSEL" => {
                output.push(0x28);
                output.push(instructions[1].parse::<u64>()?)
            }

            //this block is the same as the u64 ops because bit positions are equivalent for aligned values
            "SAND" => output.push(0x14),
            "SOR" => output.push(0x15),
            "SXOR" => output.push(0x16),
            "SNOT" => output.push(0x17),

            //stack manipulation
            "PUSH" => {
                output.push(0x30);
                output.push(instructions[1].parse::<u64>()?)
            } //push hardcoded
            "POP" => output.push(0x31),  //just delete the value
            "DUP" => output.push(0x32),  //copy value
            "SWAP" => output.push(0x33), //swap top two values

            //alternate type pushing, compile-time only differences
            "PUSHF" => {
                output.push(0x30 /*0x34*/);
                output.push(u64::from_ne_bytes(
                    instructions[1].parse::<f64>()?.to_ne_bytes(),
                ))
            }
            "PUSHS" => {
                output.push(0x30 /*0x35*/);
                output.push(u64::from_be_bytes([
                    instructions[1].parse::<u8>()?,
                    instructions[2].parse::<u8>()?,
                    instructions[3].parse::<u8>()?,
                    instructions[4].parse::<u8>()?,
                    instructions[5].parse::<u8>()?,
                    instructions[6].parse::<u8>()?,
                    instructions[7].parse::<u8>()?,
                    instructions[8].parse::<u8>()?,
                ]))
            }

            "JMP" => {
                output.push(0x40);
                output.push(self.labels[instructions[1]])
            } //unconditional jump
            "JZ" => {
                output.push(0x41);
                output.push(self.labels[instructions[1]])
            } //conditional jump
            "CALL" => {
                output.push(0x42);
                output.push(self.labels[instructions[1]])
            } //call a label, push address of next to call stack
            "RET" => output.push(0x43), //pop value from call stack and jump back to caller

            "LABEL" => {
                output.push(0x44);
            } //label marker: no execution, just a placeholder to jump to
            "VAR" => {
                output.push(0x45);
                output.push(0x00);
            } //variable header; always inits vars to zero
            "PUSHVAR" => {
                if let Some(val) = self.variables.get(instructions[1]) {
                    output.push(0x46);
                    output.push(*val)
                }
            } //push a value stored in a variable to the stack
            "POPVAR" => {
                if let Some(val) = self.variables.get(instructions[1]) {
                    output.push(0x47);
                    output.push(*val)
                }
            } //save the top value of the stack to a variable
            "FRAME" => {
                output.push(0x48);
                output.push(instructions[2].parse::<u64>()?);
                for _ in 0..instructions[2].parse::<u64>()? {
                    output.push(0)
                }
            } //multi-address holding site--struct, more dense variables
            "GETFRAME" => {
                output.push(0x49);
                output.push(self.frames.get(instructions[1]).ok_or("Error")?.0);
                output.push(instructions[2].parse::<u64>()?)
            } //reads a value from the frame with name [1] at position [2]
            "SETFRAME" => {
                output.push(0x4A);
                output.push(self.frames.get(instructions[1]).ok_or("Error")?.0);
                output.push(instructions[2].parse::<u64>()?)
            } //writes a value to the frame with name [1] at position [2]

            "PRINT64" => output.push(0x50),   //prints u64
            "PRINT8X8" => output.push(0x51),  //prints 8u8
            "PRINTC64" => output.push(0x52),  //prints a 64-bit unicode char, probably will fail
            "PRINTC8X8" => output.push(0x53), //prints 8 characters from 8u8
            "NEWLINE" => output.push(0x54),   //prints a return char
            "PRINTF" => output.push(0x55),    //prints a floating point num

            _ => output.push(0x00),
        }
        self.binary.append(&mut output);
        Ok(())
    }
}

struct Node {
    rule: Vec<u64>,
    stack: Vec<u64>,
    downs: Vec<Arc<Mutex<Node>>>,
}

impl Clone for Node {
    fn clone(&self) -> Self {
        Self {
            rule: self.rule.clone(),
            stack: vec![],
            downs: self.downs.clone(),
        }
    }
}

impl Node {
    pub fn new(rule: Vec<u64>, subordinates: Vec<Arc<Mutex<Node>>>) -> Node {
        Node {
            rule,
            stack: vec![],
            downs: subordinates,
        }
    }

    pub fn blank() -> Node {
        Node {
            rule: vec![],
            stack: vec![],
            downs: vec![],
        }
    }

    pub fn load(&mut self, filename: &String) -> Result<(), Box<dyn std::error::Error>> {
        let mut bin_name = filename.clone();
        bin_name.push_str(".bin");
        let mut binfile =
            File::open(&bin_name).expect(format!("Failed to open file {}", bin_name).as_str());
        let mut readbytes = Vec::new();
        binfile.read_to_end(&mut readbytes)?;

        let mut parsed_vals = vec![];
        for chunk in readbytes.chunks(8) {
            if chunk.len() == 8 {
                let arr: [u8; 8] = chunk.try_into()?;
                parsed_vals.push(u64::from_be_bytes(arr));
            }
        }
        self.rule = parsed_vals;
        Ok(())
    }

    pub fn forward(&mut self, mut data: Vec<u64>) -> Vec<u64> {
        self.stack.append(&mut data);
        self.execute();
        let mut out_vec: Vec<u64> = vec![];
        let num_read;
        if let Some(top) = self.stack.pop() {
            num_read = top;
            for _ in 0..num_read {
                if let Some(next_value) = self.stack.pop() {
                    out_vec.push(next_value);
                }
            }
        } else {
            out_vec.push(0);
        }
        out_vec
    }

    fn execute(&mut self) -> Option<()> {
        let mut i: usize = 0;
        let mut ret: Vec<usize> = vec![];
        while i <= self.rule.len() {
            if let Some(code) = self.rule.get(i) {
                match code {
                    //basic codes
                    0x00 => {}
                    0x01 => {
                        break;
                    }
                    0x02 => {
                        self.stack.push(0);
                    }

                    //arithmetic
                    0x10 => {
                        let a = self.stack.pop()?;
                        let b = self.stack.pop()?;
                        self.stack.push(a + b);
                    } //add
                    0x11 => {
                        let a = self.stack.pop()?;
                        let b = self.stack.pop()?;
                        self.stack.push(a - b);
                    } //sub
                    0x12 => {
                        let a = self.stack.pop()?;
                        let b = self.stack.pop()?;
                        self.stack.push(a * b);
                    } //mul
                    0x13 => {
                        let a = self.stack.pop()?;
                        let b = self.stack.pop()?;
                        self.stack.push(a / b);
                    } //div

                    //bitwise
                    0x14 => {
                        let a = self.stack.pop()?;
                        let b = self.stack.pop()?;
                        self.stack.push(a & b);
                    } //andB
                    0x15 => {
                        let a = self.stack.pop()?;
                        let b = self.stack.pop()?;
                        self.stack.push(a | b);
                    } //orB
                    0x16 => {
                        let a = self.stack.pop()?;
                        let b = self.stack.pop()?;
                        self.stack.push(a ^ b);
                    } //xorB
                    0x17 => {
                        let a = self.stack.pop()?;
                        self.stack.push(!a)
                    } //notB

                    //bitshift
                    0x18 => {
                        let a = self.stack.pop()?;
                        let b = self.stack.pop()?;
                        self.stack.push(a << b % 64);
                    } //shL
                    0x19 => {
                        let a = self.stack.pop()?;
                        let b = self.stack.pop()?;
                        self.stack.push(a >> b % 64);
                    } //shR

                    //floating-point arithmetic
                    0x1A => {
                        let a = f64::from_ne_bytes(self.stack.pop()?.to_ne_bytes());
                        let b = f64::from_ne_bytes(self.stack.pop()?.to_ne_bytes());
                        self.stack.push(u64::from_ne_bytes((a + b).to_ne_bytes()))
                    } //float add
                    0x1B => {
                        let a = f64::from_ne_bytes(self.stack.pop()?.to_ne_bytes());
                        let b = f64::from_ne_bytes(self.stack.pop()?.to_ne_bytes());
                        self.stack.push(u64::from_ne_bytes((a - b).to_ne_bytes()))
                    } //float sub
                    0x1C => {
                        let a = f64::from_ne_bytes(self.stack.pop()?.to_ne_bytes());
                        let b = f64::from_ne_bytes(self.stack.pop()?.to_ne_bytes());
                        self.stack.push(u64::from_ne_bytes((a * b).to_ne_bytes()))
                    } //float mul
                    0x1D => {
                        let a = f64::from_ne_bytes(self.stack.pop()?.to_ne_bytes());
                        let b = f64::from_ne_bytes(self.stack.pop()?.to_ne_bytes());
                        self.stack.push(u64::from_ne_bytes((a / b).to_ne_bytes()))
                    } //float div

                    //float <--> int conversions
                    0x1E => {
                        let a = self.stack.pop()?;
                        self.stack
                            .push(u64::from_ne_bytes((a as f64).to_ne_bytes()))
                    }
                    0x1F => {
                        let a = self.stack.pop()?;
                        self.stack.push(a as u64)
                    }

                    //simd-ish: operates on arrays of 8u8
                    0x20 => {
                        let a = self.stack.pop()?.to_le_bytes();
                        let b = self.stack.pop()?.to_le_bytes();
                        self.stack.push(u64::from_le_bytes({
                            let mut out: [u8; 8] = [0; 8];
                            for i in 0..8 {
                                out[i] = a[i] + b[i]
                            }
                            out
                        }))
                    } //8u8 add
                    0x21 => {
                        let a = self.stack.pop()?.to_le_bytes();
                        let b = self.stack.pop()?.to_le_bytes();
                        self.stack.push(u64::from_le_bytes({
                            let mut out: [u8; 8] = [0; 8];
                            for i in 0..8 {
                                out[i] = a[i] - b[i]
                            }
                            out
                        }))
                    } //8u8 sub
                    0x22 => {
                        let a = self.stack.pop()?.to_le_bytes();
                        let b = self.stack.pop()?.to_le_bytes();
                        self.stack.push(u64::from_le_bytes({
                            let mut out: [u8; 8] = [0; 8];
                            for i in 0..8 {
                                out[i] = a[i] * b[i]
                            }
                            out
                        }))
                    } //8u8 mul
                    0x23 => {
                        let a = self.stack.pop()?.to_le_bytes();
                        let b = self.stack.pop()?.to_le_bytes();
                        self.stack.push(u64::from_le_bytes({
                            let mut out: [u8; 8] = [0; 8];
                            for i in 0..8 {
                                out[i] = a[i] / b[i]
                            }
                            out
                        }))
                    } //8u8 div

                    //simd-ish reorder
                    0x24 => {
                        let a = self.stack.pop()?.to_le_bytes();
                        let mut out: [u8; 8] = [0; 8];
                        for i in 0..8 {
                            out[i] = a[(i + 1).rem_euclid(8)]
                        }
                        self.stack.push(u64::from_le_bytes(out))
                    } //
                    0x25 => {
                        let a = self.stack.pop()?.to_le_bytes();
                        let mut out: [u8; 8] = [0; 8];
                        for i in 0..8 {
                            out[i] = a[(i - 1).rem_euclid(8)]
                        }
                        self.stack.push(u64::from_le_bytes(out))
                    }
                    0x26 => {
                        let mut a = self.stack.pop()?.to_le_bytes();
                        a.reverse();
                        self.stack.push(u64::from_le_bytes(a))
                    } //flips vector
                    0x27 => {
                        let mut ctr: u64 = 0;
                        for a in self.stack.pop()?.to_le_bytes().iter() {
                            ctr += *a as u64;
                        }
                        self.stack.push(ctr)
                    } //sum of vector
                    0x28 => {
                        let a = self.stack.pop()?.to_le_bytes();
                        let addr = self.rule.get(i + 1)?.rem_euclid(8) as usize;
                        let mut buf = [0u8; 8];
                        buf[addr] = a[addr];
                        self.stack.push(u64::from_le_bytes(buf))
                    } //select

                    //stack manipulation
                    0x30 => {
                        self.stack.push(*self.rule.get(i + 1)?);
                        i += 1;
                        println!("{i} pushed data {} to stack", self.rule.get(i)?)
                    } //push
                    0x31 => {
                        self.stack.pop()?;
                    } //pop
                    0x32 => {
                        let a = self.stack.pop()?;
                        self.stack.push(a);
                        self.stack.push(a)
                    } //dup
                    0x33 => {
                        let a = self.stack.pop()?;
                        let b = self.stack.pop()?;
                        self.stack.push(a);
                        self.stack.push(b)
                    } //swap

                    //control flow
                    0x40 => i = *self.rule.get(i + 1)? as usize, //jmp
                    0x41 => {
                        if self.stack.pop()? == 0 {
                            i = *self.rule.get(i + 1)? as usize;
                        }
                    } //jz
                    0x42 => {
                        ret.push(i);
                        i = self.rule[i + 1] as usize
                    } //call
                    0x43 => i = ret.pop()?,                      //return

                    //Labels and variables
                    0x44 => {} //label
                    0x45 => {
                        i += 1;
                    } //var //don't execute data of var
                    0x46 => {
                        self.stack
                            .push(*self.rule.get(*self.rule.get(i + 1)? as usize)?);
                        i += 1;
                    } //push variable to stack
                    0x47 => {
                        let index = *self.rule.get(i + 1)? as usize;
                        self.rule[index] = self.stack.pop()?;
                        i += 1;
                    } //pop and write to variable
                    0x48 => {
                        i += *self.rule.get(i + 1)? as usize;
                        i += 1;
                    } //frame
                    0x49 => {
                        self.stack.push(*self.rule.get(
                            (*self.rule.get((i + 1) as usize)?
                                + *self.rule.get((i + 2) as usize)?
                                + 1) as usize,
                        )?);
                        i += 2;
                        println!("{i} Read frame, got data {}", self.stack.last()?)
                    } //frame get
                    0x4A => {
                        let a = (*self.rule.get(i + 1)? + *self.rule.get(i + 2)? + 1) as usize;
                        let b = self.rule.get_mut(a)?;
                        *b = self.stack.pop()?;
                        i += 2;
                        println!("{i} Wrote data {} to frame at {a}", self.rule.get(a)?)
                    } //frame write
                    //risky operation: 0x48 => { i += self.stack.pop()? as usize }, //jmps //Jump to index at top of stack
                    //risky operation: 0x49 => { if self.stack.pop()? == 0 { i += self.stack.pop()? as usize } }, //jzs //Jump to value 2nd of stack if 1st = 0

                    //Basic IO operations
                    0x50 => {
                        print!("{}", self.stack.pop()?)
                    }
                    0x51 => {
                        let bytes = self.stack.pop()?.to_be_bytes();
                        for num in bytes {
                            print!("{} ", num)
                        }
                    }
                    0x52 => {}
                    0x53 => {
                        let bytes = self.stack.pop()?.to_be_bytes();
                        for num in bytes {
                            println!("{}", char::from(num))
                        }
                    }
                    0x54 => println!(),
                    0x55 => {
                        print!("{}", f64::from_ne_bytes(self.stack.pop()?.to_ne_bytes()))
                    } //print floating point number
                    //0x55 => {self.stack.push()} //read chars from stdio
                    42000000 => {
                        self.flash();
                        break;
                    }
                    _ => {}
                }
            }
            i += 1;
        }
        Some(())
    }

    fn flash(&mut self) {
        self.rule = self.stack.clone();
        self.stack = vec![];
    }

    pub fn run(&mut self, data: Vec<u64>) -> Vec<u64> {
        let mut out_vec = vec![];
        while let Some(a) = self.downs.iter().next() {
            let b = a;
            out_vec.append(&mut b.lock().unwrap().run(data.clone()));
        }
        if out_vec.len() == 0 {
            out_vec = data.clone()
        }
        self.forward(out_vec)
    }
}
